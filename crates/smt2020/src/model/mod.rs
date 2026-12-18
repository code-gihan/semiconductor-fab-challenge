//! The SMT2020 fab as a DEVS coupled model.
//!
//! ```text
//!  Release ──► Mes ──► Transport ──► Cell[k] ──┐   Cell[k] = ToolGroup k ⇄ Equipment k.1 … k.n
//!               ▲ │                         │  │
//!               │ └──► Transducer ◄─────────┘  │   segments closed
//!               └──────── finished lots ◄──────┘
//! ```
//!
//! * [`Release`] releases lots at their order dates.
//! * [`Mes`] tracks lots along their routes: critical queue time segments
//!   opened, lot-to-lens dedications, sampling, rework and completion.
//! * [`Transport`] delays lots by the travel time between tool group locations.
//! * [`ToolGroup`] queues lots and dispatches them to its tools. The tool
//!   groups read each other's queues from the [`Floor`].
//! * [`Equipment`] sets up, loads, processes (table, cascade or batch) and
//!   unloads, and is subject to breakdowns and preventive maintenance. A lot
//!   that starts processing at the exit step of its critical queue time
//!   segment closes the segment there.
//! * [`Transducer`] is the experimental frame: lot releases and completions,
//!   work in process and critical queue time segments, from the MES and the
//!   tools.

mod dispatch;
mod equipment;
mod floor;
mod mes;
mod release;
mod tool_group;
mod transducer;
mod transport;

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use des_engine::SimTime;
use devs::Coupled;

use crate::dataset::{Dataset, Distribution, ProcessUnit, ProductId, Rank, SetupId, StepSpec};
use crate::lot::{Lot, QueueTimeWindow};
use crate::strategy::Strategy;
use crate::times;
use dispatch::Offer;

pub(crate) use equipment::{Equipment, ToolState, ToolStatistics};
pub(crate) use floor::Floor;
pub(crate) use mes::{Mes, StepStatistics};
pub(crate) use release::Release;
pub(crate) use tool_group::{QueueIntegral, ToolGroup};
pub(crate) use transducer::{LotStatistics, QueueTimeCounts, QueueTimeStatistics, Transducer, VIOLATION_THRESHOLDS};
pub(crate) use transport::Transport;

/// The message type exchanged by all fab models.
#[derive(Clone, Debug)]
pub(crate) enum FabMessage {
    Lot(Lot),
    /// Work a tool group assigns to one of its tools.
    Job(Job),
    /// A tool can take one more job.
    Offer {
        tool: u32,
        offer: Offer,
    },
    /// The tool withdraws its offer (breakdown or maintenance due).
    Withdraw {
        tool: u32,
    },
    Record(Record),
}

/// A single lot, or a batch of compatible lots processed together.
#[derive(Clone, Debug)]
pub(crate) enum Job {
    Lot(Lot),
    Batch(Vec<Lot>),
}

impl Job {
    pub fn lots(&self) -> &[Lot] {
        match self {
            Job::Lot(lot) => std::slice::from_ref(lot),
            Job::Batch(lots) => lots,
        }
    }

    pub fn lots_mut(&mut self) -> &mut [Lot] {
        match self {
            Job::Lot(lot) => std::slice::from_mut(lot),
            Job::Batch(lots) => lots,
        }
    }

    /// The lot that determines the step of the job.
    pub fn first(&self) -> &Lot {
        &self.lots()[0]
    }
}

/// Observations sent to the [`Transducer`].
#[derive(Clone, Debug)]
pub(crate) enum Record {
    Released {
        product: ProductId,
        priority: u32,
    },
    /// A lot finished its route.
    Completed(Lot),
    /// A lot finished processing the first step of a critical queue time segment.
    QueueTimeOpened { product: ProductId, window: QueueTimeWindow },
    /// A lot started processing at the exit step of its critical queue time segment.
    QueueTimeClosed { product: ProductId, window: QueueTimeWindow, started: SimTime },
}

/// Static data shared by all atomic models of one simulation.
pub(crate) struct FabData {
    pub dataset: Dataset,
    pub routes: Vec<RouteData>,
    /// The ranking criteria of each tool group, which order its waiting lots
    /// unless the strategy does.
    pub ranks: Vec<Vec<Rank>>,
    /// The strategy of every tool group, if it orders or holds lots.
    pub strategy: Option<Strategy>,
}

/// Quantities derived from a product's route.
pub(crate) struct RouteData {
    /// Expected raw processing time from each step to the end of the route,
    /// as a per-lot and a per-wafer part; one more entry (zero) for the route
    /// end. A step counts with the probability that a lot is processed there
    /// (`StepPercent`), as in AutoSched's theoretical cycle time.
    pub remaining: Vec<(SimTime, SimTime)>,
    /// Batch compatibility keys: route, product family and step name ids.
    pub route_id: u32,
    pub family_id: u32,
    pub step_name_ids: Vec<u32>,
    /// QTS data of each step inside a critical queue time segment.
    pub slack: Vec<Option<SegmentShare>>,
}

/// The share of a critical queue time segment allotted up to a step (CQT
/// study, eqs. 2–6). With lot size `w`, raw processing times `p = a + w·b`
/// make both the cumulated flow time `C` up to the step and the segment
/// total `T` linear in `w`, so they are stored as (constant, per wafer).
#[derive(Clone, Copy, Debug)]
pub(crate) struct SegmentShare {
    pub limit: SimTime,
    /// `None` at the exit step, whose latest start is the segment deadline.
    pub interior: Option<InteriorShare>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct InteriorShare {
    pub cumulated: (f64, f64),
    pub total: (f64, f64),
    pub raw: (f64, f64),
}

impl SegmentShare {
    /// Latest start of the step after the segment opened (eq. 6):
    /// `CQT · C(w) / T(w) − p(w)`.
    pub fn latest_start(&self, wafers: u32) -> SimTime {
        let Some(share) = self.interior else { return self.limit };
        let at = |(constant, per_wafer): (f64, f64)| constant + per_wafer * f64::from(wafers);
        let allotted = self.limit.as_milliseconds() as f64 * at(share.cumulated) / at(share.total);
        SimTime::from_milliseconds((allotted - at(share.raw)).round() as i64)
    }
}

/// Local flow factor of each (product, step): average step cycle time divided
/// by the raw processing time. Required by the QTS ranking.
pub type FlowFactors = HashMap<(String, String), f64>;

impl FabData {
    /// The data of `dataset`, its tool groups ordering lots by `strategy` or
    /// else by `ranks` or else by their own criteria, and holding the lots
    /// `strategy` holds.
    pub fn new(
        dataset: &Dataset,
        ranks: Option<&[Rank]>,
        strategy: Option<&Strategy>,
        flow_factors: Option<&FlowFactors>,
    ) -> FabData {
        // Names of routes, product families and steps as numbers, so that
        // batch compatibility compares numbers.
        let mut ids: HashMap<&str, u32> = HashMap::new();
        fn id<'a>(ids: &mut HashMap<&'a str, u32>, name: &'a str) -> u32 {
            let next = ids.len() as u32;
            *ids.entry(name).or_insert(next)
        }
        let routes = dataset
            .products
            .iter()
            .map(|product| {
                let steps = &product.steps;
                let mut remaining = vec![(SimTime::ZERO, SimTime::ZERO); steps.len() + 1];
                for (index, step) in steps.iter().enumerate().rev() {
                    let (lot, wafer) = raw_time(step);
                    let (lot_after, wafer_after) = remaining[index + 1];
                    remaining[index] =
                        (step.sampling.expected(lot) + lot_after, step.sampling.expected(wafer) + wafer_after);
                }
                let slack = match flow_factors {
                    Some(factors) => segment_shares(&product.name, steps, factors),
                    None => vec![None; steps.len()],
                };
                RouteData {
                    remaining,
                    route_id: id(&mut ids, &product.route),
                    family_id: id(&mut ids, &product.family),
                    step_name_ids: steps.iter().map(|step| id(&mut ids, &step.name)).collect(),
                    slack,
                }
            })
            .collect();
        let ranks = dataset
            .tool_groups
            .iter()
            .map(|group| ranks.map_or_else(|| group.ranks.clone(), <[Rank]>::to_vec))
            .collect();
        let strategy = strategy.filter(|strategy| strategy.orders() || strategy.holds()).cloned();
        FabData { dataset: dataset.clone(), routes, ranks, strategy }
    }

    pub fn step(&self, lot: &Lot) -> &StepSpec {
        &self.dataset.products[lot.product.index()].steps[lot.step.index()]
    }

    /// Number of steps of the lot's route.
    pub fn step_count(&self, lot: &Lot) -> usize {
        self.dataset.products[lot.product.index()].steps.len()
    }

    /// Raw processing time of the lot's current step.
    pub fn step_raw_time(&self, lot: &Lot) -> SimTime {
        let (per_lot, per_wafer) = raw_time(self.step(lot));
        per_lot + times(per_wafer, i64::from(lot.wafers))
    }

    /// Raw processing time the lot still needs up to, excluding, step `to`:
    /// its current step in full, the later ones as expected.
    pub fn remaining_raw_time(&self, lot: &Lot, to: usize) -> SimTime {
        let remaining = &self.routes[lot.product.index()].remaining;
        let (per_lot_after, per_wafer_after) = remaining[lot.step.index() + 1];
        let (per_lot_to, per_wafer_to) = remaining[to];
        let later = per_lot_after - per_lot_to + times(per_wafer_after - per_wafer_to, i64::from(lot.wafers));
        self.step_raw_time(lot) + later
    }

    /// The setup a tool with setup `current` must perform before `step`, as a
    /// duration distribution, or `None` if no setup is needed. Lookup order:
    /// `setup.txt` from `current`, `setup.txt` from any setup, the route's
    /// `STIME`, zero.
    pub fn setup_time(&self, current: Option<SetupId>, step: &StepSpec) -> Option<Distribution> {
        let setup = step.setup.as_ref()?;
        if !setup.always && current == Some(setup.setup) {
            return None;
        }
        let times = &self.dataset.setup_times;
        let time = current
            .and_then(|from| times.get(&(Some(from), setup.setup)))
            .or_else(|| times.get(&(None, setup.setup)))
            .copied()
            .or(setup.time)
            .unwrap_or(Distribution::Constant(SimTime::ZERO));
        Some(time)
    }
}

/// Mean raw processing time of a lot at `step` as (per lot, per wafer):
/// a cascade of `n` units with interval `I` and unit time `P` takes
/// `(n - 1)·max(I, P - I) + P`; without cascading the interval is `P`.
fn raw_time(step: &StepSpec) -> (SimTime, SimTime) {
    let unit_time = step.process_time.mean();
    match step.unit {
        ProcessUnit::Lot | ProcessUnit::Batch => (unit_time, SimTime::ZERO),
        ProcessUnit::Wafer => {
            let interval = step.interval.unwrap_or(unit_time);
            let spacing = interval.max(unit_time - interval);
            (unit_time - spacing, spacing)
        }
    }
}

/// QTS segment shares of the steps inside each critical queue time segment
/// of a route. The segment's flow times `C` and `T` count each step as
/// expected (`StepPercent`); `p` is the full time of the step the lot is at.
/// Steps without a measured flow factor are taken to have no waiting time
/// (flow factor 1).
fn segment_shares(product: &str, steps: &[StepSpec], factors: &FlowFactors) -> Vec<Option<SegmentShare>> {
    let mut shares = vec![None; steps.len()];
    let millis = |(lot, wafer): (SimTime, SimTime)| (lot.as_milliseconds() as f64, wafer.as_milliseconds() as f64);
    let raw = |index: usize| millis(raw_time(&steps[index]));
    let expected = |index: usize| {
        let ((lot, wafer), sampling) = (raw_time(&steps[index]), steps[index].sampling);
        millis((sampling.expected(lot), sampling.expected(wafer)))
    };
    let factor = |index: usize| factors.get(&(product.to_owned(), steps[index].name.clone())).copied().unwrap_or(1.0);
    let scaled = |(constant, per_wafer): (f64, f64), by: f64| (constant * by, per_wafer * by);
    let add = |a: (f64, f64), b: (f64, f64)| (a.0 + b.0, a.1 + b.1);
    for (entrance, step) in steps.iter().enumerate() {
        let Some(segment) = &step.queue_time else { continue };
        let exit = segment.until.index();
        // TT = Σ FF·p over the interior steps + (FF − 1)·p at the exit (eq. 3).
        let total = (entrance + 1..exit)
            .map(|k| scaled(expected(k), factor(k)))
            .fold(scaled(expected(exit), factor(exit) - 1.0), add);
        let mut cumulated = (0.0, 0.0);
        #[allow(clippy::needless_range_loop, reason = "the step index reads three tables")]
        for index in entrance + 1..exit {
            cumulated = add(cumulated, scaled(expected(index), factor(index)));
            let interior = InteriorShare { cumulated, total, raw: raw(index) };
            shares[index] = Some(SegmentShare { limit: segment.limit, interior: Some(interior) });
        }
        shares[exit] = Some(SegmentShare { limit: segment.limit, interior: None });
    }
    shares
}

/// Builds the fab coupled model.
pub(crate) fn fab(data: &Arc<FabData>, seed: u64) -> Coupled<FabMessage> {
    let mut root = Coupled::new();
    let release = root.add_atomic(Release::new(data.clone()));
    let mes = root.add_atomic(Mes::new(data.clone(), seed));
    let transport = root.add_atomic(Transport::new(data.clone(), seed));
    let transducer = root.add_atomic(Transducer::new(data));
    let floor = Rc::new(Floor::new(data.dataset.tool_groups.len()));
    root.couple(release, release::OUT, mes, mes::RELEASED);
    root.couple(mes, mes::MOVE, transport, transport::IN);
    root.couple(mes, mes::RECORD, transducer, transducer::IN);

    for (group, spec) in data.dataset.tool_groups.iter().enumerate() {
        let mut cell = Coupled::new();
        let tool_group = cell.add_atomic(ToolGroup::new(data.clone(), floor.clone(), group));
        cell.couple_input(CELL_ARRIVAL, tool_group, tool_group::ARRIVAL);
        for tool in 0..spec.tools.len() {
            let equipment = cell.add_atomic(Equipment::new(data.clone(), group, tool, seed));
            cell.couple(tool_group, tool_group::assign_port(tool), equipment, equipment::JOB);
            cell.couple(equipment, equipment::STATUS, tool_group, tool_group::STATUS);
            cell.couple_output(equipment, equipment::DONE, CELL_DONE);
            cell.couple_output(equipment, equipment::RECORD, CELL_RECORD);
        }
        let cell = root.add_coupled(cell);
        root.couple(transport, transport::to_tool_group(group), cell, CELL_ARRIVAL);
        root.couple(cell, CELL_DONE, mes, mes::FINISHED);
        root.couple(cell, CELL_RECORD, transducer, transducer::IN);
    }
    root
}

/// Ports of a cell (tool group with its tools).
const CELL_ARRIVAL: devs::Port = 0;
const CELL_DONE: devs::Port = 0;
const CELL_RECORD: devs::Port = 1;

/// Stream numbers for the random generators: one per model and purpose.
pub(crate) mod streams {
    pub const MES: u64 = 1;
    pub const TRANSPORT: u64 = 2;

    /// Purposes of a tool's streams.
    pub const FAILURES: u64 = 0;
    pub const MAINTENANCE: u64 = 1;
    pub const WORK: u64 = 2;

    pub fn equipment(group: usize, tool: usize, purpose: u64) -> u64 {
        1 << 48 | (group as u64) << 24 | (tool as u64) << 4 | purpose
    }
}

#[cfg(test)]
mod tests;
