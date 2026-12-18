//! A simulation run of a dataset: configuration, execution and reports.

mod report;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use des_engine::{EventList, SimTime};
use devs::{Finished, Network, Observer, Simulator};

use crate::dataset::{Dataset, ProductId, Rank};
use crate::error::{Error, Result};
use crate::strategy::Strategy;
use crate::model::{
    self, Equipment, FabData, FabMessage, FlowFactors, LotStatistics, Mes, QueueIntegral, QueueTimeStatistics,
    StepStatistics, ToolGroup, ToolStatistics, Transducer,
};
use crate::table::{Column, Table};

/// Settings of one simulation run.
#[derive(Clone, Debug)]
pub struct Config {
    /// Seed of all random streams.
    pub seed: u64,
    /// End of the warm-up: reports cover the time from here on.
    pub warmup: SimTime,
    /// Lot ranking criteria applied by every tool group instead of the
    /// dataset's, e.g. the CQT study's `[Priority, LeastSetup,
    /// QueueTimeCriticalRatio, CriticalRatio]`.
    pub ranks: Option<Vec<Rank>>,
    /// A strategy every tool group orders its lots by instead of `ranks` or
    /// the dataset's criteria, and holds lots by; one without keys leaves the
    /// order to those. A strategy with keys not with `ranks`.
    pub strategy: Option<Strategy>,
    /// Local flow factors for [`Rank::QueueTimeSlack`]: a table with the
    /// columns `product`, `step` and `flow_factor`, as the
    /// [`Report::StepFlowFactors`] of a previous run gives them.
    pub flow_factors: Option<Table>,
}

impl Default for Config {
    fn default() -> Self {
        Config { seed: 1, warmup: SimTime::ZERO, ranks: None, strategy: None, flow_factors: None }
    }
}

/// Key performance indicators since the warm-up, see [`Run::report`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    /// Throughput, cycle time, flow factor, on-time delivery and WIP of all lots.
    Fab,
    /// As [`Report::Fab`], by product.
    Products,
    /// As [`Report::Fab`], by lot priority (regular, hot and super hot lots).
    Priorities,
    /// As [`Report::Fab`], by product and priority.
    LotTypes,
    /// Time shares of the tool states, counts and mean queue, by tool group.
    /// The queue counts apart the lots waiting for the one tool their
    /// lot-to-lens dedication saved, as AutoSched's family wait list does.
    ToolGroups,
    /// As [`Report::ToolGroups`], by area.
    Areas,
    /// As [`Report::ToolGroups`], by tool.
    Tools,
    /// Critical queue time violations by product (CQT study, section 4.3).
    QueueTimes,
    /// Mean cycle time over raw processing time of each step of each product.
    StepFlowFactors,
}

names!(Report {
    Fab => "fab",
    Products => "products",
    Priorities => "priorities",
    LotTypes => "lot_types",
    ToolGroups => "tool_groups",
    Areas => "areas",
    Tools => "tools",
    QueueTimes => "queue_times",
    StepFlowFactors => "step_flow_factors",
});

/// The fab at the end of one simulated week, counted since the warm-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Week {
    pub time: SimTime,
    /// Lots in the fab.
    pub wip: i64,
    pub released: u64,
    pub completed: u64,
    /// Critical queue time segments counted, and those violated: those lots
    /// closed, and those still open past their deadline.
    pub queue_times: u64,
    pub queue_time_violations: u64,
}

/// A simulation of one dataset with one configuration, ready to run.
pub struct Simulation {
    data: Arc<FabData>,
    simulator: Simulator<FabMessage, Progress>,
    warmup: SimTime,
}

impl Simulation {
    /// Builds the fab of `dataset` under `config`. `on_week` sees the fab at
    /// the end of every simulated week after the warm-up while it runs.
    pub fn new(dataset: &Dataset, config: &Config, on_week: impl FnMut(&Week) + 'static) -> Result<Simulation> {
        let ranks = config.ranks.as_deref();
        if let Some(ranks) = ranks
            && (ranks.is_empty() || ranks.iter().enumerate().any(|(i, rank)| ranks[..i].contains(rank)))
        {
            return Err(Error::new("ranks must be distinct and not empty"));
        }
        let strategy = config.strategy.as_ref();
        if ranks.is_some() && strategy.is_some_and(Strategy::orders) {
            return Err(Error::new("a run orders lots by ranks or by a strategy's keys, not both"));
        }
        let flow_factors = config.flow_factors.as_ref().map(flow_factors).transpose()?;
        if ranks.is_some_and(|ranks| ranks.contains(&Rank::QueueTimeSlack)) && flow_factors.is_none() {
            return Err(Error::new("ranking by queue time slack needs flow factors"));
        }
        if config.warmup < SimTime::ZERO {
            return Err(Error::new("the warm-up cannot be negative"));
        }
        let data = Arc::new(FabData::new(dataset, ranks, strategy, flow_factors.as_ref()));
        let progress = Progress { baseline: None, weeks: Vec::new(), on_week: Box::new(on_week) };
        // The pending events, one per scheduled model, are few, and most are due
        // at once (`ta = 0`): the sorted list inserts them at its front.
        let simulator = Simulator::new(model::fab(&data, config.seed), EventList::new(), progress);
        Ok(Simulation { data, simulator, warmup: config.warmup })
    }

    /// Simulates every event up to and including `end`, which must not lie
    /// before the end of the warm-up.
    pub fn run(self, end: SimTime) -> Result<Run> {
        if end < self.warmup {
            return Err(Error::new("the run must not end before the warm-up"));
        }
        Ok(Run { data: self.data, finished: self.simulator.run(end, self.warmup) })
    }
}

/// A finished run: its reports and weekly progress.
pub struct Run {
    data: Arc<FabData>,
    finished: Finished<FabMessage, Progress>,
}

impl Run {
    /// The end of the run.
    pub fn end(&self) -> SimTime {
        self.finished.end()
    }

    /// Number of state transitions, a measure of the work simulated.
    pub fn transitions(&self) -> u64 {
        self.finished.network().transitions()
    }

    /// Wall-clock time the run took.
    pub fn elapsed(&self) -> Duration {
        self.finished.elapsed()
    }

    /// The fab at the end of every simulated week after the warm-up.
    pub fn weeks(&self) -> &[Week] {
        &self.finished.observer().weeks
    }

    /// Key performance indicators of the statistics window, from the end of
    /// the warm-up to the end of the run.
    pub fn report(&self, kind: Report) -> Table {
        let window = self.window();
        match kind {
            Report::Fab => self.lot_report(&window, false, false),
            Report::Products => self.lot_report(&window, true, false),
            Report::Priorities => self.lot_report(&window, false, true),
            Report::LotTypes => self.lot_report(&window, true, true),
            Report::ToolGroups => self.tool_report(&window, report::ToolLevel::Group),
            Report::Areas => self.tool_report(&window, report::ToolLevel::Area),
            Report::Tools => self.tool_report(&window, report::ToolLevel::Tool),
            Report::QueueTimes => self.queue_time_report(&window),
            Report::StepFlowFactors => self.step_flow_factor_report(&window),
        }
    }

    fn window(&self) -> Statistics {
        let end = Statistics::of(self.end(), &self.finished.network());
        end.since(self.finished.observer().baseline.as_ref())
    }
}

/// Watches the run: keeps the statistics at the end of the warm-up and
/// records every week after it.
struct Progress {
    /// `None` without a warm-up: the statistics then count from time zero.
    baseline: Option<Statistics>,
    weeks: Vec<Week>,
    on_week: Box<dyn FnMut(&Week)>,
}

impl Observer<FabMessage> for Progress {
    fn warm_up_ended(&mut self, now: SimTime, network: &Network<FabMessage>) {
        self.baseline = Some(Statistics::of(now, network));
    }

    fn week_passed(&mut self, now: SimTime, network: &Network<FabMessage>) {
        let window = Statistics::of(now, network).since(self.baseline.as_ref());
        let lots = window.lots.values();
        let queue_times = window.queue_times.iter().map(QueueTimeStatistics::counted);
        let week = Week {
            time: now,
            wip: lots.clone().map(|statistics| statistics.wip).sum(),
            released: lots.clone().map(|statistics| statistics.released).sum(),
            completed: lots.map(|statistics| statistics.completed).sum(),
            queue_times: queue_times.clone().map(|counted| counted.segments).sum(),
            queue_time_violations: queue_times.map(|counted| counted.violated).sum(),
        };
        (self.on_week)(&week);
        self.weeks.push(week);
    }
}

/// Cumulative statistics of all models at one time; the statistics of a
/// window are the difference of two of these.
#[derive(Clone)]
struct Statistics {
    time: SimTime,
    lots: BTreeMap<(ProductId, u32), LotStatistics>,
    queue_times: Vec<QueueTimeStatistics>,
    /// Tools in tool group order.
    tools: Vec<ToolStatistics>,
    /// Time integrals of each tool group's queue length.
    queues: Vec<QueueIntegral>,
    steps: Vec<Vec<StepStatistics>>,
}

impl Statistics {
    fn of(now: SimTime, network: &Network<FabMessage>) -> Statistics {
        let transducer = network.models::<Transducer>().next().expect("the fab has a transducer");
        Statistics {
            time: now,
            lots: transducer.lots_at(now),
            queue_times: transducer.queue_times_at(now),
            tools: network.models::<Equipment>().map(|tool| tool.statistics_at(now)).collect(),
            queues: network.models::<ToolGroup>().map(|group| group.queue_integral_at(now)).collect(),
            steps: network.models::<Mes>().next().expect("the fab has an MES").steps().to_vec(),
        }
    }

    /// The statistics of the window from `start`, an earlier state, to these;
    /// from time zero if there is no `start`.
    fn since(self, start: Option<&Statistics>) -> Statistics {
        let Some(start) = start else { return self };
        let lots = self
            .lots
            .iter()
            .map(|(key, statistics)| (*key, statistics.since(&start.lots.get(key).cloned().unwrap_or_default())))
            .collect();
        Statistics {
            time: self.time - start.time,
            lots,
            queue_times: self.queue_times.iter().zip(&start.queue_times).map(|(now, then)| now.since(then)).collect(),
            tools: self.tools.iter().zip(&start.tools).map(|(now, then)| now.since(then)).collect(),
            queues: self.queues.iter().zip(&start.queues).map(|(now, then)| now.since(then)).collect(),
            steps: self
                .steps
                .iter()
                .zip(&start.steps)
                .map(|(now, then)| now.iter().zip(then).map(|(now, then)| now.since(then)).collect())
                .collect(),
        }
    }
}

/// Reads local flow factors from a table with the columns `product`, `step`
/// and `flow_factor`.
fn flow_factors(table: &Table) -> Result<FlowFactors> {
    let missing = |name: &str| Error::new(format!("flow factor table: column {name} is missing or of another type"));
    let text = |name: &str| match table.column(name) {
        Some(Column::Text(values)) => Ok(values),
        _ => Err(missing(name)),
    };
    let Some(Column::Float(factors)) = table.column("flow_factor") else { return Err(missing("flow_factor")) };
    let (products, steps) = (text("product")?, text("step")?);
    let mut result = HashMap::new();
    for ((product, step), &factor) in products.iter().zip(steps).zip(factors) {
        if !(factor.is_finite() && factor > 0.0) {
            return Err(Error::new(format!("flow factor table: {product} step {step} has flow factor {factor}")));
        }
        if result.insert((product.clone(), step.clone()), factor).is_some() {
            return Err(Error::new(format!("flow factor table: {product} step {step} appears twice")));
        }
    }
    Ok(result)
}
