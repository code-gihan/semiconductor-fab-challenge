//! Key performance indicators of a statistics window.

use std::collections::BTreeMap;

use des_engine::SimTime;

use super::{Run, Statistics};
use crate::dataset::ProductId;
use crate::model::{
    LotStatistics, QueueIntegral, QueueTimeCounts, QueueTimeStatistics, ToolState, ToolStatistics, VIOLATION_THRESHOLDS,
};
use crate::table::Table;

pub(super) enum ToolLevel {
    Tool,
    Group,
    Area,
}

/// Tool states in the column order of AutoSched's station reports.
const REPORTED_STATES: [ToolState; ToolState::COUNT] = [
    ToolState::Down,
    ToolState::Maintenance,
    ToolState::Setup,
    ToolState::Load,
    ToolState::Unload,
    ToolState::Process,
    ToolState::Idle,
];

/// States in which a tool works on lots.
const UTILIZED_STATES: [ToolState; 4] = [ToolState::Setup, ToolState::Load, ToolState::Unload, ToolState::Process];

fn in_units(millis: f64, unit: SimTime) -> f64 {
    millis / unit.as_milliseconds() as f64
}

fn percent(part: f64, whole: f64) -> f64 {
    100.0 * part / whole
}

impl LotStatistics {
    fn mean_cycle_time(&self) -> f64 {
        self.cycle_time as f64 / self.completed as f64
    }

    /// Sample standard deviation, computed exactly up to the final division.
    fn cycle_time_deviation(&self) -> f64 {
        let n = i128::from(self.completed);
        let scaled_variance = n * self.cycle_time_squared - self.cycle_time * self.cycle_time;
        (scaled_variance as f64 / (n * (n - 1)) as f64).sqrt()
    }
}

impl Run {
    /// Lot statistics, grouped by product and/or priority.
    pub(super) fn lot_report(&self, window: &Statistics, by_product: bool, by_priority: bool) -> Table {
        let mut groups: BTreeMap<(Option<ProductId>, Option<u32>), LotStatistics> = BTreeMap::new();
        if !by_product && !by_priority {
            groups.insert((None, None), LotStatistics::default());
        }
        for (&(product, priority), statistics) in &window.lots {
            let key = (by_product.then_some(product), by_priority.then_some(priority));
            groups.entry(key).or_default().add(statistics);
        }
        let products = &self.data.dataset.products;
        let mut table = Table::new();
        if by_product {
            let names = groups.keys().map(|(product, _)| products[product.expect("grouped").index()].name.clone());
            table = table.with("product", names.collect::<Vec<_>>());
        }
        if by_priority {
            let priorities = groups.keys().map(|(_, priority)| i64::from(priority.expect("grouped")));
            table = table.with("priority", priorities.collect::<Vec<_>>());
        }
        let window_length = window.time.as_milliseconds() as f64;
        let counts = |count: fn(&LotStatistics) -> u64| groups.values().map(|s| count(s) as i64).collect::<Vec<_>>();
        let values = |value: &dyn Fn(&LotStatistics) -> f64| groups.values().map(value).collect::<Vec<_>>();
        table
            .with("released", counts(|s| s.released))
            .with("completed", counts(|s| s.completed))
            .with("cycle_time_mean_days", values(&|s| in_units(s.mean_cycle_time(), SimTime::from_days(1))))
            .with("cycle_time_std_days", values(&|s| in_units(s.cycle_time_deviation(), SimTime::from_days(1))))
            .with("flow_factor_mean", values(&|s| s.flow_factor / s.completed as f64))
            .with("on_time_percent", values(&|s| percent(s.on_time as f64, s.completed as f64)))
            .with("wip_mean_lots", values(&|s| s.wip_integral as f64 / window_length))
    }

    /// Tool statistics, by tool or summed over tool groups or areas.
    pub(super) fn tool_report(&self, window: &Statistics, level: ToolLevel) -> Table {
        let dataset = &self.data.dataset;
        let groups = &dataset.tool_groups;
        // (group, tool) of every tool, in the order of the tool statistics.
        let tools =
            groups.iter().enumerate().flat_map(|(group, spec)| (0..spec.tools.len()).map(move |tool| (group, tool)));
        let mut rows: BTreeMap<usize, (i64, ToolStatistics)> = BTreeMap::new();
        for (index, ((group, _), statistics)) in tools.clone().zip(&window.tools).enumerate() {
            let key = match level {
                ToolLevel::Tool => index,
                ToolLevel::Group => group,
                ToolLevel::Area => groups[group].area.index(),
            };
            let (count, sum) = rows.entry(key).or_default();
            *count += 1;
            sum.add(statistics);
        }
        let keys: Vec<usize> = rows.keys().copied().collect();
        let tools: Vec<(usize, usize)> = tools.collect();
        let area_of = |group: usize| dataset.areas[groups[group].area.index()].clone();
        let mut table = match level {
            ToolLevel::Tool => Table::new()
                .with("tool", keys.iter().map(|&i| groups[tools[i].0].tools[tools[i].1].clone()).collect::<Vec<_>>())
                .with("tool_group", keys.iter().map(|&i| groups[tools[i].0].name.clone()).collect::<Vec<_>>())
                .with("area", keys.iter().map(|&i| area_of(tools[i].0)).collect::<Vec<_>>()),
            ToolLevel::Group => Table::new()
                .with("tool_group", keys.iter().map(|&group| groups[group].name.clone()).collect::<Vec<_>>())
                .with("area", keys.iter().map(|&group| area_of(group)).collect::<Vec<_>>()),
            ToolLevel::Area => {
                Table::new().with("area", keys.iter().map(|&area| dataset.areas[area].clone()).collect::<Vec<_>>())
            }
        };
        let window_length = window.time.as_milliseconds() as f64;
        let counts =
            |count: fn(&ToolStatistics) -> u64| rows.values().map(|(_, s)| count(s) as i64).collect::<Vec<_>>();
        if !matches!(level, ToolLevel::Tool) {
            table = table.with("tools", rows.values().map(|(count, _)| *count).collect::<Vec<_>>());
        }
        table = table
            .with("lots", counts(|s| s.lots))
            .with("wafers", counts(|s| s.wafers))
            .with("jobs", counts(|s| s.jobs))
            .with("setups", counts(|s| s.setups))
            .with("maintenances", counts(|s| s.maintenances))
            .with("breakdowns", counts(|s| s.breakdowns));
        let share = |(count, statistics): &(i64, ToolStatistics), states: &[ToolState]| {
            let time: i64 = states.iter().map(|&state| statistics.state_time[state as usize].as_milliseconds()).sum();
            percent(time as f64, *count as f64 * window_length)
        };
        for state in REPORTED_STATES {
            let values = rows.values().map(|row| share(row, &[state])).collect::<Vec<_>>();
            table = table.with(&format!("{}_percent", state.name()), values);
        }
        table = table
            .with("utilization_percent", rows.values().map(|row| share(row, &UTILIZED_STATES)).collect::<Vec<_>>());
        if matches!(level, ToolLevel::Group) {
            let mean = |lots: fn(&QueueIntegral) -> i128| {
                keys.iter().map(|&group| lots(&window.queues[group]) as f64 / window_length).collect::<Vec<_>>()
            };
            table = table
                .with("queue_mean_lots", mean(|queue| queue.group))
                .with("dedicated_queue_mean_lots", mean(|queue| queue.dedicated));
        }
        table
    }

    /// Critical queue time segments by product, as in the CQT study: over the
    /// segments that lots closed and those still open past their deadline,
    /// the share of violations, of violations longer than 1, 2 and 4 hours,
    /// the mean violation (AVL) and the mean earliness (AONT), a segment on
    /// time adding no violation and a late one no earliness.
    pub(super) fn queue_time_report(&self, window: &Statistics) -> Table {
        let products = &self.data.dataset.products;
        let rows: Vec<QueueTimeCounts> = window.queue_times.iter().map(QueueTimeStatistics::counted).collect();
        let values = |value: &dyn Fn(&QueueTimeCounts) -> f64| rows.iter().map(value).collect::<Vec<_>>();
        let mut table = Table::new()
            .with("product", products.iter().map(|product| product.name.clone()).collect::<Vec<_>>())
            .with("segments", rows.iter().map(|s| s.segments as i64).collect::<Vec<_>>())
            .with("violated_percent", values(&|s| percent(s.violated as f64, s.segments as f64)));
        for (index, threshold) in VIOLATION_THRESHOLDS.iter().enumerate() {
            let name = format!("violated_{}h_percent", threshold.as_milliseconds() / SimTime::from_hours(1).as_milliseconds());
            table = table.with(&name, values(&|s| percent(s.violated_by[index] as f64, s.segments as f64)));
        }
        table
            .with("violation_mean_hours", values(&|s| in_units(s.violation as f64 / s.segments as f64, SimTime::from_hours(1))))
            .with("earliness_mean_hours", values(&|s| in_units(s.earliness as f64 / s.segments as f64, SimTime::from_hours(1))))
    }

    /// Every step that lots finished in the window: mean cycle time (from
    /// leaving the previous step), mean raw processing time, and their ratio.
    pub(super) fn step_flow_factor_report(&self, window: &Statistics) -> Table {
        let dataset = &self.data.dataset;
        let mut rows = Vec::new();
        for (product, steps) in window.steps.iter().enumerate() {
            for (step, statistics) in steps.iter().enumerate().filter(|(_, statistics)| statistics.lots > 0) {
                rows.push((product, step, *statistics));
            }
        }
        let spec = |&(product, step, _): &(usize, usize, _)| &dataset.products[product].steps[step];
        let mean = |total: i128, lots: u64| in_units(total as f64 / lots as f64, SimTime::from_hours(1));
        Table::new()
            .with(
                "product",
                rows.iter().map(|&(product, ..)| dataset.products[product].name.clone()).collect::<Vec<_>>(),
            )
            .with("step", rows.iter().map(|row| spec(row).name.clone()).collect::<Vec<_>>())
            .with(
                "tool_group",
                rows.iter()
                    .map(|row| dataset.tool_groups[spec(row).tool_group.index()].name.clone())
                    .collect::<Vec<_>>(),
            )
            .with("lots", rows.iter().map(|(.., s)| s.lots as i64).collect::<Vec<_>>())
            .with("cycle_time_mean_hours", rows.iter().map(|(.., s)| mean(s.cycle_time, s.lots)).collect::<Vec<_>>())
            .with(
                "raw_process_time_mean_hours",
                rows.iter().map(|(.., s)| mean(s.raw_time, s.lots)).collect::<Vec<_>>(),
            )
            .with("flow_factor", rows.iter().map(|(.., s)| s.cycle_time as f64 / s.raw_time as f64).collect::<Vec<_>>())
    }
}
