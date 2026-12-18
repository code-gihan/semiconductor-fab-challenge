//! Building the model data from the input tables. Every rule the model
//! needs its data to follow is checked here, whatever source the tables came
//! from; errors name the table and row (counted from 0) at fault.

use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::str::FromStr;

use des_engine::SimTime;

use super::sheet::parse_date;
use super::tables::*;
use super::*;

/// The outcome of checking one row: the problem is reported with its table and row.
type Checked<T> = std::result::Result<T, String>;

pub(super) fn build(name: String, tables: Tables) -> Result<Data> {
    let start_date = start_date(&FabRow::from_table(&tables.fab)?)?;
    let mut names = Names::default();
    let min_runs = min_runs(&MinRunRow::from_table(&tables.min_runs)?, &mut names.setups)?;
    let setup_times = setup_times(&SetupRow::from_table(&tables.setups)?, &mut names.setups)?;
    let mut tool_groups = tool_groups(&ToolGroupRow::from_table(&tables.tool_groups)?, &mut names)?;
    breakdowns(&BreakdownRow::from_table(&tables.breakdowns)?, &names.areas, &mut tool_groups)?;
    maintenances(&MaintenanceRow::from_table(&tables.maintenances)?, &names.areas, &mut tool_groups)?;
    let steps = StepRow::from_table(&tables.steps)?;
    let routes = routes(&steps, &tool_groups, &mut names.setups)?;
    let products = products(&ProductRow::from_table(&tables.products)?, &routes)?;
    let mut orders = releases(&ReleaseRow::from_table(&tables.releases)?, &products)?;
    orders.extend(wip(&WipRow::from_table(&tables.wip)?, &products)?);
    let transport = transport(&TransportRow::from_table(&tables.transport)?, &mut names.locations)?;
    if products.is_empty() || tool_groups.is_empty() {
        return Err(Error::new("the model has no products or no tool groups"));
    }
    Ok(Data {
        name,
        tables,
        start_date,
        areas: names.areas.list,
        tool_groups,
        products,
        orders,
        setup_times,
        min_runs,
        transport,
    })
}

fn invalid(table: &str, row: usize, problem: impl Display) -> Error {
    Error::new(format!("{table} row {row}: {problem}"))
}

/// Checks each row of `table` with `check`, reporting the first problem.
fn each<'a, R, T>(table: &str, rows: &'a [R], mut check: impl FnMut(&'a R) -> Checked<T>) -> Result<Vec<T>> {
    rows.iter().enumerate().map(|(row, record)| check(record).map_err(|problem| invalid(table, row, problem))).collect()
}

/// Interned names with their indices in first-seen order.
#[derive(Default)]
struct NameList {
    list: Vec<String>,
    index: HashMap<String, usize>,
}

impl NameList {
    fn intern(&mut self, name: &str) -> usize {
        if let Some(&index) = self.index.get(name) {
            return index;
        }
        self.list.push(name.to_owned());
        self.index.insert(name.to_owned(), self.list.len() - 1);
        self.list.len() - 1
    }

    fn get(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }
}

#[derive(Default)]
struct Names {
    areas: NameList,
    locations: NameList,
    setups: NameList,
}

/// What a downtime of the tables applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    /// Every tool group of an area.
    Area,
    ToolGroup,
}

names!(Scope {
    Area => "area",
    ToolGroup => "tool_group",
});

/// What the interval of a maintenance counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Counter {
    SimTime,
    Wafers,
}

names!(Counter {
    SimTime => "time",
    Wafers => "wafers",
});

/// When a step sets up a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SetupWhen {
    /// Only when the tool has another setup.
    Need,
    Always,
}

names!(SetupWhen {
    Need => "need",
    Always => "always",
});

fn named<T: FromStr<Err = Error>>(name: &str) -> Checked<T> {
    name.parse().map_err(|error: Error| error.to_string())
}

/// The names of a comma-separated list; an empty cell is an empty list.
fn list<T: FromStr<Err = Error>>(cell: &str) -> Checked<Vec<T>> {
    cell.split(',').map(str::trim).filter(|name| !name.is_empty()).map(named).collect()
}

fn required<'a>(value: &'a str, column: &str) -> Checked<&'a str> {
    if value.is_empty() { Err(format!("{column} is empty")) } else { Ok(value) }
}

/// A whole number of at least `min` that fits a `u32`.
fn count(value: i64, column: &str, min: u32) -> Checked<u32> {
    u32::try_from(value)
        .ok()
        .filter(|&value| value >= min)
        .ok_or_else(|| format!("{column} = {value} must be a whole number from {min} to {}", u32::MAX))
}

fn duration(millis: i64, column: &str) -> Checked<SimTime> {
    if millis < 0 { Err(format!("{column} = {millis} must not be negative")) } else { Ok(SimTime::from_milliseconds(millis)) }
}

/// Checks that a column that does not apply holds zero.
fn zero<T: Default + PartialEq>(value: T, column: &str, reason: &str) -> Checked<()> {
    if value == T::default() { Ok(()) } else { Err(format!("{column} must be 0 {reason}")) }
}

fn percent(value: f64, column: &str) -> Checked<Probability> {
    if !(0.0..=100.0).contains(&value) {
        return Err(format!("{column} = {value} is not a percentage from 0 to 100"));
    }
    let scale = Probability::ONE.parts_per_million() as f64 / 100.0;
    Ok(Probability::from_parts_per_million((value * scale).round() as u32))
}

/// The distribution in the columns `<name>_distribution`, `<name>_ms` and
/// `<name>_offset_ms`.
fn distribution(kind: &str, mean: i64, offset: i64, name: &str) -> Checked<Distribution> {
    let mean = duration(mean, &format!("{name}_ms"))?;
    let offset_column = format!("{name}_offset_ms");
    match kind {
        "constant" | "exponential" if offset != 0 => {
            Err(format!("{offset_column} must be 0 for a {kind} distribution"))
        }
        "constant" => Ok(Distribution::Constant(mean)),
        "exponential" => Ok(Distribution::Exponential { mean }),
        "uniform" => {
            let half_width = duration(offset, &offset_column)?;
            if half_width > mean {
                return Err(format!("{offset_column} exceeds {name}_ms: negative durations"));
            }
            Ok(Distribution::Uniform { mean, half_width })
        }
        other => Err(format!("{name}_distribution = {other:?} is not one of constant, uniform, exponential")),
    }
}

fn start_date(rows: &[FabRow]) -> Result<i64> {
    let [row] = rows else { return Err(Error::new("fab: the table must have exactly one row")) };
    parse_date(&row.start_date)
        .ok_or_else(|| invalid("fab", 0, format!("start_date {:?} is not a date MM/DD/YYYY HH:MM:SS", row.start_date)))
}

fn min_runs(rows: &[MinRunRow], setups: &mut NameList) -> Result<HashMap<SetupId, u32>> {
    let mut runs = HashMap::new();
    each("min_runs", rows, |row| {
        let setup = SetupId::new(setups.intern(required(&row.setup, "setup")?));
        if runs.insert(setup, count(row.lots, "lots", 1)?).is_some() {
            return Err(format!("setup {} has a minimum run already", row.setup));
        }
        Ok(())
    })?;
    Ok(runs)
}

fn setup_times(rows: &[SetupRow], setups: &mut NameList) -> Result<HashMap<(Option<SetupId>, SetupId), Distribution>> {
    let mut times = HashMap::new();
    each("setups", rows, |row| {
        let from = (!row.from_setup.is_empty()).then(|| SetupId::new(setups.intern(&row.from_setup)));
        let to = SetupId::new(setups.intern(required(&row.to_setup, "to_setup")?));
        let time = distribution(&row.time_distribution, row.time_ms, row.time_offset_ms, "time")?;
        if times.insert((from, to), time).is_some() {
            return Err(format!("the change from {:?} to {} has a setup time already", row.from_setup, row.to_setup));
        }
        Ok(())
    })?;
    Ok(times)
}

fn tool_groups(rows: &[ToolGroupRow], names: &mut Names) -> Result<Vec<ToolGroupSpec>> {
    let mut seen = HashSet::new();
    each("tool_groups", rows, |row| {
        let name = required(&row.tool_group, "tool_group")?;
        if !seen.insert(name) {
            return Err(format!("tool group {name} is defined twice"));
        }
        let tools = count(row.tools, "tools", 1)?;
        let ranks: Vec<Rank> = list(&row.ranks)?;
        if ranks.is_empty() {
            return Err("ranks names no ranking criterion".to_owned());
        }
        if let Some(rank) = ranks.iter().enumerate().find_map(|(i, rank)| ranks[..i].contains(rank).then_some(rank)) {
            return Err(format!("ranks repeats {}", rank.name()));
        }
        Ok(ToolGroupSpec {
            name: name.to_owned(),
            tools: (1..=tools).map(|i| if i == 1 { name.to_owned() } else { format!("{name}_{i}") }).collect(),
            area: AreaId::new(names.areas.intern(required(&row.area, "area")?)),
            location: LocationId::new(names.locations.intern(required(&row.location, "location")?)),
            load: duration(row.load_ms, "load_ms")?,
            unload: duration(row.unload_ms, "unload_ms")?,
            capacity: count(row.capacity, "capacity", 1)?,
            batching: list(&row.batching)?,
            rule: named(&row.rule)?,
            ranks,
            wake: named(&row.wake)?,
            downtimes: Vec::new(),
        })
    })
}

/// Adds `kind` to the tool groups that `scope` and `target` name.
fn attach(
    scope: &str,
    target: &str,
    kind: DowntimeKind,
    areas: &NameList,
    groups: &mut [ToolGroupSpec],
) -> Checked<()> {
    let scope: Scope = named(scope)?;
    let targets: Vec<usize> = match scope {
        Scope::Area => {
            let area = areas.get(target).map(AreaId::new);
            (0..groups.len()).filter(|&group| Some(groups[group].area) == area).collect()
        }
        Scope::ToolGroup => groups.iter().position(|group| group.name == target).into_iter().collect(),
    };
    if targets.is_empty() {
        return Err(format!("no tool group matches {} {target:?}", scope.name()));
    }
    for group in targets {
        groups[group].downtimes.push(kind);
    }
    Ok(())
}

fn breakdowns(rows: &[BreakdownRow], areas: &NameList, groups: &mut [ToolGroupSpec]) -> Result<()> {
    each("breakdowns", rows, |row| {
        let time_to_failure = distribution(
            &row.time_to_failure_distribution,
            row.time_to_failure_ms,
            row.time_to_failure_offset_ms,
            "time_to_failure",
        )?;
        if time_to_failure.mean() == SimTime::ZERO {
            return Err("time_to_failure_ms must be positive".to_owned());
        }
        let kind = DowntimeKind::Breakdown {
            first: distribution(&row.first_distribution, row.first_ms, row.first_offset_ms, "first")?,
            time_to_failure,
            repair: distribution(&row.repair_distribution, row.repair_ms, row.repair_offset_ms, "repair")?,
        };
        attach(&row.scope, &row.target, kind, areas, groups)
    })?;
    Ok(())
}

fn maintenances(rows: &[MaintenanceRow], areas: &NameList, groups: &mut [ToolGroupSpec]) -> Result<()> {
    each("maintenances", rows, |row| {
        let (every, first) = match named(&row.counter)? {
            Counter::SimTime => {
                zero(row.every_wafers, "every_wafers", "for a counter of time")?;
                zero(row.first_wafers, "first_wafers", "for a counter of time")?;
                let every = duration(row.every_ms, "every_ms")?;
                if every == SimTime::ZERO {
                    return Err("every_ms must be positive".to_owned());
                }
                (Interval::SimTime(every), Interval::SimTime(duration(row.first_ms, "first_ms")?))
            }
            Counter::Wafers => {
                zero(row.every_ms, "every_ms", "for a counter of wafers")?;
                zero(row.first_ms, "first_ms", "for a counter of wafers")?;
                let every = u64::try_from(row.every_wafers).ok().filter(|&every| every > 0);
                let every = every.ok_or_else(|| format!("every_wafers = {} must be positive", row.every_wafers))?;
                let first = u64::try_from(row.first_wafers)
                    .map_err(|_| format!("first_wafers = {} must not be negative", row.first_wafers))?;
                (Interval::Wafers(every), Interval::Wafers(first))
            }
        };
        let duration = distribution(&row.duration_distribution, row.duration_ms, row.duration_offset_ms, "duration")?;
        attach(&row.scope, &row.target, DowntimeKind::Maintenance { first, every, duration }, areas, groups)
    })?;
    Ok(())
}

/// The steps of every route, by route name, in the order the routes first appear.
fn routes<'a>(
    rows: &'a [StepRow],
    groups: &[ToolGroupSpec],
    setups: &mut NameList,
) -> Result<HashMap<&'a str, Vec<StepSpec>>> {
    let mut members: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut position = HashMap::new();
    for (row, step) in rows.iter().enumerate() {
        let route = required(&step.route, "route").map_err(|problem| invalid("steps", row, problem))?;
        let index = *position.entry(route).or_insert_with(|| {
            members.push((route, Vec::new()));
            members.len() - 1
        });
        members[index].1.push(row);
    }
    let group_index: HashMap<&str, ToolGroupId> =
        groups.iter().enumerate().map(|(i, group)| (group.name.as_str(), ToolGroupId::new(i))).collect();
    members
        .into_iter()
        .map(|(route, members)| Ok((route, route_steps(rows, &members, groups, &group_index, setups)?)))
        .collect()
}

/// The steps of one route: the rows `members` of `rows`, in processing order.
fn route_steps(
    rows: &[StepRow],
    members: &[usize],
    groups: &[ToolGroupSpec],
    group_index: &HashMap<&str, ToolGroupId>,
    setups: &mut NameList,
) -> Result<Vec<StepSpec>> {
    let fail = |i: usize, problem: String| {
        let row = &rows[members[i]];
        invalid("steps", members[i], format!("route {} step {}: {problem}", row.route, row.step))
    };
    let mut index = HashMap::new();
    for (i, &row) in members.iter().enumerate() {
        let name = required(&rows[row].step, "step").map_err(|problem| fail(i, problem))?;
        if index.insert(name, i).is_some() {
            return Err(fail(i, "the step is twice in the route".to_owned()));
        }
    }
    let route = Route { rows, members, index, groups, group_index };
    let mut steps: Vec<StepSpec> = Vec::with_capacity(members.len());
    for i in 0..members.len() {
        let step = route.step(i, &steps, setups).map_err(|problem| fail(i, problem))?;
        steps.push(step);
    }
    // A released lot starts at the first step; sampling decides only later steps.
    if steps.first().is_some_and(|step| step.sampling != Probability::ONE) {
        return Err(fail(0, "the first step of a route must always be processed".to_owned()));
    }
    // A segment opens at a process end and closes at a process start, so its
    // ends are never skipped and rework never returns a lot inside an open
    // segment to or before the segment's start.
    for (start, step) in steps.iter().enumerate() {
        let Some(segment) = &step.queue_time else { continue };
        let end = segment.until.index();
        if step.sampling != Probability::ONE || steps[end].sampling != Probability::ONE {
            return Err(fail(start, "both ends of a critical queue time segment must always be processed".to_owned()));
        }
        if let Some(i) =
            (start..end).find(|&i| steps[i].rework.as_ref().is_some_and(|rework| rework.step.index() <= start))
        {
            return Err(fail(i, "rework must not leave an open critical queue time segment".to_owned()));
        }
    }
    Ok(steps)
}

/// One route under construction: its rows and what they refer to.
struct Route<'a> {
    rows: &'a [StepRow],
    /// The rows of the route's steps, in processing order.
    members: &'a [usize],
    /// Position in the route of each step name.
    index: HashMap<&'a str, usize>,
    groups: &'a [ToolGroupSpec],
    group_index: &'a HashMap<&'a str, ToolGroupId>,
}

impl Route<'_> {
    fn row(&self, i: usize) -> &StepRow {
        &self.rows[self.members[i]]
    }

    /// The position of the step that `column` names.
    fn step_named(&self, name: &str, column: &str) -> Checked<usize> {
        self.index.get(name).copied().ok_or_else(|| format!("{column} {name} is not a step of the route"))
    }

    /// Step `i`, whose earlier steps are `before`.
    fn step(&self, i: usize, before: &[StepSpec], setups: &mut NameList) -> Checked<StepSpec> {
        let row = self.row(i);
        let group_name = required(&row.tool_group, "tool_group")?;
        let tool_group =
            *self.group_index.get(group_name).ok_or_else(|| format!("tool group {group_name} is not defined"))?;
        let group = &self.groups[tool_group.index()];
        let unit: ProcessUnit = named(&row.process_unit)?;
        let batch = match (unit, group.batching.is_empty()) {
            (ProcessUnit::Batch, false) => {
                let size = BatchSize {
                    min: count(row.batch_min, "batch_min", 1)?,
                    max: count(row.batch_max, "batch_max", 1)?,
                };
                if size.min > size.max {
                    return Err("batch_min must not exceed batch_max".to_owned());
                }
                Some(size)
            }
            (ProcessUnit::Batch, true) => return Err(format!("batch step on {group_name}, which does not batch")),
            (_, false) => return Err(format!("{group_name} batches, so process_unit must be batch")),
            (_, true) => {
                zero(row.batch_min, "batch_min", "for a step that does not batch")?;
                zero(row.batch_max, "batch_max", "for a step that does not batch")?;
                None
            }
        };
        let interval = match duration(row.cascade_interval_ms, "cascade_interval_ms")? {
            SimTime::ZERO => None,
            _ if unit == ProcessUnit::Batch => return Err("a batch step has no cascade interval".to_owned()),
            interval => Some(interval),
        };
        if interval.is_some() != (group.capacity > 1) {
            return Err("a cascade interval is required exactly on tool groups with a capacity above 1".to_owned());
        }
        let save_tool_for = match row.dedication_step.as_str() {
            "" => None,
            name => {
                let target = self.step_named(name, "dedication_step")?;
                if target <= i || self.row(target).tool_group != group_name {
                    return Err("dedication_step must be a later step on the same tool group".to_owned());
                }
                Some(StepIndex::new(target))
            }
        };
        let rework = match row.rework_step.as_str() {
            "" => {
                zero(row.rework_percent, "rework_percent", "without a rework_step")?;
                None
            }
            name => {
                let target = self.step_named(name, "rework_step")?;
                if target > i {
                    return Err("rework_step must not be a later step".to_owned());
                }
                Some(Rework {
                    probability: percent(row.rework_percent, "rework_percent")?,
                    step: StepIndex::new(target),
                })
            }
        };
        let queue_time = match row.queue_time_step.as_str() {
            "" => {
                zero(row.queue_time_limit_ms, "queue_time_limit_ms", "without a queue_time_step")?;
                None
            }
            name => {
                let until = self.step_named(name, "queue_time_step")?;
                if until <= i {
                    return Err("queue_time_step must be a later step".to_owned());
                }
                let limit = duration(row.queue_time_limit_ms, "queue_time_limit_ms")?;
                Some(QueueTimeLimit { until: StepIndex::new(until), limit })
            }
        };
        let previous_segment_end =
            before.iter().rev().find_map(|step| step.queue_time.as_ref().map(|segment| segment.until));
        if queue_time.is_some() && previous_segment_end.is_some_and(|until| until.index() > i) {
            return Err("critical queue time segments must not overlap".to_owned());
        }
        let process_time = distribution(
            &row.process_time_distribution,
            row.process_time_ms,
            row.process_time_offset_ms,
            "process_time",
        )?;
        if process_time.mean() == SimTime::ZERO {
            return Err("process_time_ms must be positive".to_owned());
        }
        Ok(StepSpec {
            name: row.step.clone(),
            tool_group,
            process_time,
            unit,
            interval,
            batch,
            setup: step_setup(row, setups)?,
            save_tool_for,
            rework,
            sampling: percent(row.sampling_percent, "sampling_percent")?,
            queue_time,
        })
    }
}

fn step_setup(row: &StepRow, setups: &mut NameList) -> Checked<Option<StepSetup>> {
    if row.setup.is_empty() {
        if !row.setup_when.is_empty() || !row.setup_time_distribution.is_empty() {
            return Err("setup_when and setup_time_distribution must be empty without a setup".to_owned());
        }
        zero(row.setup_time_ms, "setup_time_ms", "without a setup")?;
        zero(row.setup_time_offset_ms, "setup_time_offset_ms", "without a setup")?;
        return Ok(None);
    }
    let time = match row.setup_time_distribution.as_str() {
        "" => {
            zero(row.setup_time_ms, "setup_time_ms", "without a setup_time_distribution")?;
            zero(row.setup_time_offset_ms, "setup_time_offset_ms", "without a setup_time_distribution")?;
            None
        }
        kind => Some(distribution(kind, row.setup_time_ms, row.setup_time_offset_ms, "setup_time")?),
    };
    Ok(Some(StepSetup {
        setup: SetupId::new(setups.intern(&row.setup)),
        always: named::<SetupWhen>(&row.setup_when)? == SetupWhen::Always,
        time,
    }))
}

fn products(rows: &[ProductRow], routes: &HashMap<&str, Vec<StepSpec>>) -> Result<Vec<ProductSpec>> {
    let mut seen = HashSet::new();
    each("products", rows, |row| {
        let name = required(&row.product, "product")?;
        if !seen.insert(name) {
            return Err(format!("product {name} is defined twice"));
        }
        let route = required(&row.route, "route")?;
        let steps = routes.get(route).ok_or_else(|| format!("route {route} has no steps"))?;
        Ok(ProductSpec {
            name: name.to_owned(),
            family: required(&row.family, "family")?.to_owned(),
            route: route.to_owned(),
            steps: steps.clone(),
        })
    })
}

fn product_index(products: &[ProductSpec]) -> HashMap<&str, usize> {
    products.iter().enumerate().map(|(i, product)| (product.name.as_str(), i)).collect()
}

fn product<'a>(
    name: &str,
    index: &HashMap<&str, usize>,
    products: &'a [ProductSpec],
) -> Checked<(usize, &'a ProductSpec)> {
    let product = *index.get(name).ok_or_else(|| format!("product {name:?} is not defined"))?;
    Ok((product, &products[product]))
}

fn releases(rows: &[ReleaseRow], products: &[ProductSpec]) -> Result<Vec<OrderSpec>> {
    let index = product_index(products);
    each("releases", rows, |row| {
        let (product, _) = product(&row.product, &index, products)?;
        // `repeat_count` lots, or lots without end for 0.
        let repeat = match row.repeat_count {
            1 => None,
            releases => {
                let every = duration(row.repeat_every_ms, "repeat_every_ms")?;
                if every == SimTime::ZERO {
                    return Err("repeat_every_ms must be positive for a repeat_count other than 1".to_owned());
                }
                let count = match releases {
                    0 => None,
                    releases => Some(count(releases, "repeat_count", 2)?),
                };
                Some(Repeat { every, count })
            }
        };
        Ok(OrderSpec {
            product: ProductId::new(product),
            priority: count(row.priority, "priority", 0)?,
            wafers: count(row.wafers, "wafers", 1)?,
            start: SimTime::from_milliseconds(row.start_ms),
            due: SimTime::from_milliseconds(row.due_ms),
            step: StepIndex::new(0),
            repeat,
        })
    })
}

fn wip(rows: &[WipRow], products: &[ProductSpec]) -> Result<Vec<OrderSpec>> {
    let index = product_index(products);
    each("wip", rows, |row| {
        let (product, spec) = product(&row.product, &index, products)?;
        let step = spec
            .steps
            .iter()
            .position(|step| step.name == row.step)
            .ok_or_else(|| format!("step {:?} is not a step of {}", row.step, spec.name))?;
        Ok(OrderSpec {
            product: ProductId::new(product),
            priority: count(row.priority, "priority", 0)?,
            wafers: count(row.wafers, "wafers", 1)?,
            start: SimTime::from_milliseconds(row.start_ms),
            due: SimTime::from_milliseconds(row.due_ms),
            step: StepIndex::new(step),
            repeat: None,
        })
    })
}

fn transport(
    rows: &[TransportRow],
    locations: &mut NameList,
) -> Result<HashMap<(LocationId, LocationId), Distribution>> {
    let mut lanes = HashMap::new();
    each("transport", rows, |row| {
        let from = LocationId::new(locations.intern(required(&row.from_location, "from_location")?));
        let to = LocationId::new(locations.intern(required(&row.to_location, "to_location")?));
        let time = distribution(&row.time_distribution, row.time_ms, row.time_offset_ms, "time")?;
        if lanes.insert((from, to), time).is_some() {
            return Err(format!(
                "the lane from {} to {} has a travel time already",
                row.from_location, row.to_location
            ));
        }
        Ok(())
    })?;
    Ok(lanes)
}
