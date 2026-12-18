//! The column-oriented table every query returns.

use std::fmt::{self, Display, Write};

/// Named columns of equal length, in a fixed order.
///
/// Times are integer milliseconds in columns ending in `_ms` and decimal
/// hours or days in columns ending in `_hours` or `_days`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    columns: Vec<(String, Column)>,
}

/// The values of one column.
#[derive(Clone, Debug, PartialEq)]
pub enum Column {
    Int(Vec<i64>),
    Float(Vec<f64>),
    Text(Vec<String>),
}

impl Column {
    pub fn len(&self) -> usize {
        match self {
            Column::Int(values) => values.len(),
            Column::Float(values) => values.len(),
            Column::Text(values) => values.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn append(&mut self, other: Column) {
        match (self, other) {
            (Column::Int(values), Column::Int(more)) => values.extend(more),
            (Column::Float(values), Column::Float(more)) => values.extend(more),
            (Column::Text(values), Column::Text(more)) => values.extend(more),
            _ => panic!("appending a column of another type"),
        }
    }

    fn write_cell(&self, row: usize, out: &mut String) {
        match self {
            Column::Int(values) => write!(out, "{}", values[row]).expect("writing to a string"),
            Column::Float(values) => write!(out, "{}", values[row]).expect("writing to a string"),
            Column::Text(values) => {
                let text = &values[row];
                if text.contains([',', '"', '\n']) {
                    out.push('"');
                    out.push_str(&text.replace('"', "\"\""));
                    out.push('"');
                } else {
                    out.push_str(text);
                }
            }
        }
    }
}

impl From<Vec<i64>> for Column {
    fn from(values: Vec<i64>) -> Self {
        Column::Int(values)
    }
}

impl From<Vec<f64>> for Column {
    fn from(values: Vec<f64>) -> Self {
        Column::Float(values)
    }
}

impl From<Vec<String>> for Column {
    fn from(values: Vec<String>) -> Self {
        Column::Text(values)
    }
}

impl Table {
    pub fn new() -> Self {
        Table::default()
    }

    /// The table with one more column, which must have as many rows as the others.
    pub fn with(mut self, name: &str, column: impl Into<Column>) -> Self {
        let column = column.into();
        if let Some((first, values)) = self.columns.first() {
            assert_eq!(values.len(), column.len(), "column {name} has another length than {first}");
        }
        assert!(self.column(name).is_none(), "column {name} exists");
        self.columns.push((name.to_owned(), column));
        self
    }

    pub fn columns(&self) -> impl Iterator<Item = (&str, &Column)> {
        self.columns.iter().map(|(name, column)| (name.as_str(), column))
    }

    /// The columns in order, moved out of the table.
    pub fn into_columns(self) -> impl Iterator<Item = (String, Column)> {
        self.columns.into_iter()
    }

    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|(column, _)| column == name).map(|(_, column)| column)
    }

    /// Number of rows.
    pub fn len(&self) -> usize {
        self.columns.first().map_or(0, |(_, column)| column.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The rows of `tables`, which have the same columns, one after another.
    pub fn concat(tables: impl IntoIterator<Item = Table>) -> Table {
        let mut tables = tables.into_iter();
        let Some(mut result) = tables.next() else { return Table::new() };
        for table in tables {
            assert!(
                result.columns().map(|(name, _)| name).eq(table.columns().map(|(name, _)| name)),
                "concatenating tables with other columns"
            );
            for ((_, column), (_, more)) in result.columns.iter_mut().zip(table.columns) {
                column.append(more);
            }
        }
        result
    }
}

/// Comma-separated values with a header line.
impl Display for Table {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let header: Vec<&str> = self.columns().map(|(name, _)| name).collect();
        writeln!(f, "{}", header.join(","))?;
        let mut line = String::new();
        for row in 0..self.len() {
            line.clear();
            for (index, (_, column)) in self.columns.iter().enumerate() {
                if index > 0 {
                    line.push(',');
                }
                column.write_cell(row, &mut line);
            }
            writeln!(f, "{line}")?;
        }
        Ok(())
    }
}
