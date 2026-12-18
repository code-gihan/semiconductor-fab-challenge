//! The input tables: the editable form of a dataset.
//!
//! Every dataset is built from these tables, whatever its source: an
//! AutoSched model, an SMT2020 workbook or tables a user edited. One set of
//! rules ([`super::build`]) therefore checks every dataset. The columns and
//! their meaning are listed in `docs/MODEL.md` (Input tables).
//!
//! Times are integer milliseconds in columns ending in `_ms`, probabilities
//! percentages in columns ending in `_percent`. Text columns name rows of
//! other tables or one of a fixed set of words; lists in a text cell are
//! separated by commas. A random duration takes three columns:
//! `<name>_distribution` (`constant`, `uniform` or `exponential`),
//! `<name>_ms` (the mean) and `<name>_offset_ms` (the half width of a uniform
//! distribution, otherwise 0).

use crate::error::{Error, Result};
use crate::table::{Column, Table};

/// Declares the input tables: the public [`Tables`] with one [`Table`] per
/// input table and, per table, a row type that converts from and to it.
macro_rules! input_tables {
    ($(
        $(#[$doc:meta])*
        $table:ident: $row:ident { $($column:ident: $type:ty),+ $(,)? }
    )+) => {
        /// The input tables of a dataset; `docs/MODEL.md` describes their
        /// columns. A table without columns has no rows.
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct Tables {
            $($(#[$doc])* pub $table: Table,)+
        }

        impl Tables {
            /// The names of the tables.
            pub const NAMES: &'static [&'static str] = &[$(stringify!($table)),+];

            pub fn get(&self, name: &str) -> Option<&Table> {
                match name {
                    $(stringify!($table) => Some(&self.$table),)+
                    _ => None,
                }
            }

            pub fn get_mut(&mut self, name: &str) -> Option<&mut Table> {
                match name {
                    $(stringify!($table) => Some(&mut self.$table),)+
                    _ => None,
                }
            }
        }

        $(
            #[derive(Clone, Debug, Default, PartialEq)]
            pub(crate) struct $row {
                $(pub $column: $type,)+
            }

            impl Record for $row {
                const TABLE: &'static str = stringify!($table);
                const COLUMNS: &'static [(&'static str, Kind)] = &[$((stringify!($column), <$type as Cell>::KIND)),+];

                fn to_table(records: Vec<Self>) -> Table {
                    $(let mut $column = Vec::with_capacity(records.len());)+
                    for record in records {
                        $($column.push(record.$column);)+
                    }
                    Table::new()$(.with(stringify!($column), <$type as Cell>::into_column($column)))+
                }

                fn from_table(table: &Table) -> Result<Vec<Self>> {
                    let columns = schema_columns::<Self>(table)?;
                    (0..table.len())
                        .map(|row| {
                            let mut columns = columns.iter();
                            Ok($row {
                                $($column: cell(Self::TABLE, row, stringify!($column), columns.next().expect("a column per field"))?,)+
                            })
                        })
                        .collect()
                }
            }
        )+
    };
}

input_tables! {
    /// One row: `start_date`, the calendar date of simulation time zero
    /// (`MM/DD/YYYY HH:MM:SS`).
    fab: FabRow {
        start_date: String,
    }

    /// One row per tool group.
    tool_groups: ToolGroupRow {
        tool_group: String,
        area: String,
        location: String,
        tools: i64,
        capacity: i64,
        batching: String,
        rule: String,
        ranks: String,
        wake: String,
        load_ms: i64,
        unload_ms: i64,
    }

    /// One row per product.
    products: ProductRow {
        product: String,
        family: String,
        route: String,
    }

    /// One row per step of a route; a route's steps are processed in the
    /// order of their rows.
    steps: StepRow {
        route: String,
        step: String,
        description: String,
        tool_group: String,
        process_unit: String,
        process_time_distribution: String,
        process_time_ms: i64,
        process_time_offset_ms: i64,
        cascade_interval_ms: i64,
        batch_min: i64,
        batch_max: i64,
        setup: String,
        setup_when: String,
        setup_time_distribution: String,
        setup_time_ms: i64,
        setup_time_offset_ms: i64,
        dedication_step: String,
        rework_percent: f64,
        rework_step: String,
        sampling_percent: f64,
        queue_time_step: String,
        queue_time_limit_ms: i64,
    }

    /// Setup durations by setup change; an empty `from_setup` means from any setup.
    setups: SetupRow {
        from_setup: String,
        to_setup: String,
        time_distribution: String,
        time_ms: i64,
        time_offset_ms: i64,
    }

    /// Minimum run lengths of setups, kept by tool groups with the rule `minimum_run`.
    min_runs: MinRunRow {
        setup: String,
        lots: i64,
    }

    /// Unscheduled breakdowns in calendar time of a tool group or of every
    /// tool group of an area.
    breakdowns: BreakdownRow {
        breakdown: String,
        scope: String,
        target: String,
        time_to_failure_distribution: String,
        time_to_failure_ms: i64,
        time_to_failure_offset_ms: i64,
        repair_distribution: String,
        repair_ms: i64,
        repair_offset_ms: i64,
        first_distribution: String,
        first_ms: i64,
        first_offset_ms: i64,
    }

    /// Preventive maintenance of a tool group or of every tool group of an
    /// area, every so much time or so many processed wafers.
    maintenances: MaintenanceRow {
        maintenance: String,
        scope: String,
        target: String,
        counter: String,
        every_ms: i64,
        every_wafers: i64,
        first_ms: i64,
        first_wafers: i64,
        duration_distribution: String,
        duration_ms: i64,
        duration_offset_ms: i64,
    }

    /// Travel times between locations; pairs without a row take no time.
    transport: TransportRow {
        from_location: String,
        to_location: String,
        time_distribution: String,
        time_ms: i64,
        time_offset_ms: i64,
    }

    /// Lot releases, once or repeated at a fixed interval.
    releases: ReleaseRow {
        lot: String,
        product: String,
        priority: i64,
        wafers: i64,
        start_ms: i64,
        due_ms: i64,
        repeat_every_ms: i64,
        repeat_count: i64,
    }

    /// The initial work in process: lots waiting at time zero for `step`.
    wip: WipRow {
        lot: String,
        product: String,
        step: String,
        priority: i64,
        wafers: i64,
        start_ms: i64,
        due_ms: i64,
    }
}

/// The type of a column of an input table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Text,
    Int,
    Float,
}

/// A row of an input table.
pub(crate) trait Record: Sized {
    const TABLE: &'static str;
    const COLUMNS: &'static [(&'static str, Kind)];

    fn to_table(records: Vec<Self>) -> Table;

    /// The rows of `table`, which must have exactly the columns of the table.
    fn from_table(table: &Table) -> Result<Vec<Self>>;
}

/// A value type of input table columns.
pub(crate) trait Cell: Sized {
    const KIND: Kind;

    fn into_column(values: Vec<Self>) -> Column;

    /// The value in `row` of a column of a compatible type, or what is wrong with it.
    fn read(column: &Column, row: usize) -> std::result::Result<Self, String>;
}

impl Cell for String {
    const KIND: Kind = Kind::Text;

    fn into_column(values: Vec<Self>) -> Column {
        Column::Text(values)
    }

    fn read(column: &Column, row: usize) -> std::result::Result<Self, String> {
        match column {
            Column::Text(values) => Ok(values[row].clone()),
            _ => Err("must be text".to_owned()),
        }
    }
}

/// Whole numbers; a float column is read when its values are whole, as
/// tables edited with pandas or JavaScript may hold them.
impl Cell for i64 {
    const KIND: Kind = Kind::Int;

    fn into_column(values: Vec<Self>) -> Column {
        Column::Int(values)
    }

    fn read(column: &Column, row: usize) -> std::result::Result<Self, String> {
        // Below 2^63 in magnitude, so the conversion is exact.
        const LIMIT: f64 = 9_223_372_036_854_775_808.0;
        match column {
            Column::Int(values) => Ok(values[row]),
            Column::Float(values) => {
                let value = values[row];
                if value.fract() == 0.0 && value.abs() < LIMIT {
                    Ok(value as i64)
                } else {
                    Err(format!("= {value} is not a whole number"))
                }
            }
            Column::Text(_) => Err("must be a number".to_owned()),
        }
    }
}

impl Cell for f64 {
    const KIND: Kind = Kind::Float;

    fn into_column(values: Vec<Self>) -> Column {
        Column::Float(values)
    }

    fn read(column: &Column, row: usize) -> std::result::Result<Self, String> {
        match column {
            Column::Float(values) => Ok(values[row]),
            Column::Int(values) => Ok(values[row] as f64),
            Column::Text(_) => Err("must be a number".to_owned()),
        }
    }
}

/// The columns of `table` in the order of the record's fields, after checking
/// that the table has exactly the record's columns, of compatible types. A
/// table without columns has no rows; a table without rows may hold columns
/// of any type, as an empty JavaScript array has none.
fn schema_columns<R: Record>(table: &Table) -> Result<Vec<&Column>> {
    if table.columns().next().is_none() {
        return Ok(Vec::new());
    }
    let schema = || R::COLUMNS.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
    if let Some((unknown, _)) = table.columns().find(|(name, _)| R::COLUMNS.iter().all(|(column, _)| column != name)) {
        return Err(Error::new(format!("{}: unknown column {unknown:?}; the columns are {}", R::TABLE, schema())));
    }
    R::COLUMNS
        .iter()
        .map(|&(name, kind)| {
            let column = table.column(name).ok_or_else(|| {
                Error::new(format!("{}: column {name:?} is missing; the columns are {}", R::TABLE, schema()))
            })?;
            let compatible = match (kind, column) {
                (Kind::Text, Column::Text(_)) | (Kind::Int | Kind::Float, Column::Int(_) | Column::Float(_)) => true,
                _ => table.is_empty(),
            };
            if !compatible {
                let expected = if kind == Kind::Text { "text" } else { "numbers" };
                return Err(Error::new(format!("{}: column {name:?} must hold {expected}", R::TABLE)));
            }
            Ok(column)
        })
        .collect()
}

fn cell<T: Cell>(table: &str, row: usize, name: &str, column: &Column) -> Result<T> {
    T::read(column, row).map_err(|problem| Error::new(format!("{table} row {row}: {name} {problem}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_convert_to_tables_and_back() {
        let rows = vec![
            MinRunRow { setup: "SU128_1".to_owned(), lots: 7 },
            MinRunRow { setup: "SU128_2".to_owned(), lots: 5 },
        ];
        let table = MinRunRow::to_table(rows.clone());
        assert_eq!(table.len(), 2);
        assert_eq!(MinRunRow::from_table(&table).unwrap(), rows);
        assert_eq!(MinRunRow::from_table(&Table::new()).unwrap(), []);
    }

    #[test]
    fn columns_are_checked_by_name_and_type() {
        let setups = Column::Text(vec!["SU128_1".to_owned()]);
        let whole = Table::new().with("setup", setups.clone()).with("lots", vec![7.0]);
        assert_eq!(MinRunRow::from_table(&whole).unwrap()[0].lots, 7);
        let fraction = Table::new().with("setup", setups.clone()).with("lots", vec![7.5]);
        assert_eq!(
            MinRunRow::from_table(&fraction).unwrap_err().to_string(),
            "min_runs row 0: lots = 7.5 is not a whole number"
        );
        let missing = Table::new().with("setup", setups.clone());
        assert!(MinRunRow::from_table(&missing).unwrap_err().to_string().contains("column \"lots\" is missing"));
        let unknown = Table::new().with("setup", setups.clone()).with("lots", vec![7_i64]).with("lot", vec![7_i64]);
        assert!(MinRunRow::from_table(&unknown).unwrap_err().to_string().contains("unknown column \"lot\""));
        let text = Table::new().with("setup", setups).with("lots", vec!["7".to_owned()]);
        assert_eq!(
            MinRunRow::from_table(&text).unwrap_err().to_string(),
            "min_runs: column \"lots\" must hold numbers"
        );
        let empty = Table::new().with("setup", Vec::<i64>::new()).with("lots", Vec::<String>::new());
        assert_eq!(MinRunRow::from_table(&empty).unwrap(), []);
    }
}
