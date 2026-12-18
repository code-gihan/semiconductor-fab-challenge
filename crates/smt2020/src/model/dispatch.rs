//! Lot selection for a tool: ranking, setup avoidance and batch formation.

use std::cmp::Ordering;

use des_engine::SimTime;

use super::{FabData, Floor};
use crate::dataset::{BatchCriterion, Rank, Rule, SetupId, StepSpec};
use crate::lot::Lot;
use crate::strategy::{Keys, LotMeasure, ToolMeasure, compare_keys};

/// What a tool offers to its tool group: it can start one more job, and a job
/// assigned now finds `setup` on the tool, which has run `run` lots with that
/// setup since it was set up. An `idle` tool holds no job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Offer {
    pub setup: Option<SetupId>,
    pub run: u32,
    pub idle: bool,
}

/// A lot waiting in the queue of a tool group; `seq` breaks ranking ties in
/// arrival order.
#[derive(Clone, Debug)]
pub(crate) struct Waiting {
    pub lot: Lot,
    pub seq: u64,
}

/// An eligible lot the strategy does not hold, with its place in the queue
/// and, under a strategy, its keys, evaluated once per selection.
struct Candidate<'q> {
    index: usize,
    waiting: &'q Waiting,
    keys: Keys,
}

/// The lots a tool takes, as positions in the queue.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Selection {
    Lot(usize),
    Batch(Vec<usize>),
}

/// Selection of the next job for one tool of a tool group at time `now`.
pub(crate) struct Selector<'a> {
    data: &'a FabData,
    floor: &'a Floor,
    group: usize,
    tool: u32,
    offer: Offer,
    now: SimTime,
    /// With setup avoidance (`rule_LSSU`): the tool has not yet processed
    /// the minimum run of lots its setup requires.
    in_minimum_run: bool,
}

impl<'a> Selector<'a> {
    pub fn new(data: &'a FabData, floor: &'a Floor, group: usize, tool: u32, offer: Offer, now: SimTime) -> Self {
        let in_minimum_run = data.dataset.tool_groups[group].rule == Rule::MinimumRun
            && offer.setup.is_some_and(|setup| data.dataset.min_runs.get(&setup).is_some_and(|&min| offer.run < min));
        Selector { data, floor, group, tool, offer, now, in_minimum_run }
    }

    /// Whether the tool may process `lot` now: a lot-to-lens dedication of
    /// the lot's step restricts it to the saved tool, and during the minimum
    /// run of its setup the tool takes only lots that need no setup.
    pub fn eligible(&self, lot: &Lot) -> bool {
        lot.dedications.tool_for(lot.step).is_none_or(|tool| tool == self.tool)
            && (!self.in_minimum_run || self.keeps_setup(lot))
    }

    /// Mean setup time the tool needs before processing `lot`.
    pub fn setup_time(&self, lot: &Lot) -> SimTime {
        self.data.setup_time(self.offer.setup, self.data.step(lot)).map_or(SimTime::ZERO, |time| time.mean())
    }

    /// The job for the tool: the best ranked eligible lot or, on batching
    /// tool groups, the batch of the best ranked compatible eligible lots
    /// that reaches the minimum batch size. Lots the strategy holds wait.
    pub fn select(&self, queue: &[Waiting]) -> Option<Selection> {
        let spec = &self.data.dataset.tool_groups[self.group];
        let candidates = queue.iter().enumerate().filter(|(_, waiting)| self.eligible(&waiting.lot)).filter_map(
            |(index, waiting)| Some(Candidate { index, waiting, keys: self.keys(&waiting.lot, queue)? }),
        );
        if spec.batching.is_empty() {
            let best = candidates.min_by(|a, b| self.compare(a, b))?;
            return Some(Selection::Lot(best.index));
        }
        let mut ranked: Vec<Candidate> = candidates.collect();
        ranked.sort_by(|a, b| self.compare(a, b));
        self.batch(&ranked, &spec.batching)
    }

    fn keeps_setup(&self, lot: &Lot) -> bool {
        self.data.setup_time(self.offer.setup, self.data.step(lot)).is_none()
    }

    /// Lexicographic comparison by the strategy's keys or the tool group's
    /// ranking criteria, then by arrival. A criterion is evaluated only while
    /// the earlier ones tie.
    fn compare(&self, a: &Candidate, b: &Candidate) -> Ordering {
        let (lot_a, lot_b) = (&a.waiting.lot, &b.waiting.lot);
        match &self.data.strategy {
            Some(strategy) if strategy.orders() => compare_keys(&a.keys, &b.keys),
            _ => self.data.ranks[self.group]
                .iter()
                .map(|&rank| self.value(rank, lot_a).cmp(&self.value(rank, lot_b)))
                .find(|ordering| ordering.is_ne())
                .unwrap_or(Ordering::Equal),
        }
        .then(a.waiting.seq.cmp(&b.waiting.seq))
    }

    /// The keys of `lot`, waiting in `queue`, under the strategy (unused if it
    /// does not order lots), or `None` if the strategy holds the lot.
    fn keys(&self, lot: &Lot, queue: &[Waiting]) -> Option<Keys> {
        match &self.data.strategy {
            Some(strategy) => {
                strategy.keys(|measure| self.lot_measure(measure, lot), |measure| self.tool_measure(measure, queue))
            }
            None => Some(Keys::default()),
        }
    }

    /// The value of `lot` for one measure a strategy reads; times in hours.
    fn lot_measure(&self, measure: LotMeasure, lot: &Lot) -> f64 {
        // Exact below 2^53 ms (285,000 years); the division rounds the same everywhere.
        let hours = |time: SimTime| time.as_milliseconds() as f64 / 3_600_000.0;
        let steps = self.data.step_count(lot);
        match measure {
            LotMeasure::Priority => f64::from(lot.priority),
            LotMeasure::Wafers => f64::from(lot.wafers),
            LotMeasure::WaitingHours => hours(self.now - lot.arrived),
            LotMeasure::AgeHours => hours(self.now - lot.start),
            LotMeasure::SetupHours => hours(self.setup_time(lot)),
            LotMeasure::ProcessHours => hours(self.data.step_raw_time(lot)),
            LotMeasure::WorkLeftHours => hours(self.data.remaining_raw_time(lot, steps)),
            LotMeasure::StepsLeft => (steps - lot.step.index()) as f64,
            LotMeasure::DueHours => hours(lot.due - self.now),
            LotMeasure::InQueueTime => f64::from(u8::from(lot.queue_time.is_some())),
            LotMeasure::QueueTimeLeftHours => {
                lot.queue_time.map_or(f64::INFINITY, |window| hours(window.deadline() - self.now))
            }
            LotMeasure::QueueTimeWorkHours => lot
                .queue_time
                .map_or(0.0, |window| hours(self.data.remaining_raw_time(lot, window.until.index() + 1))),
            LotMeasure::NextQueuePerTool => {
                let route = &self.data.dataset.products[lot.product.index()].steps;
                route.get(lot.step.index() + 1).map_or(0.0, |next| self.per_tool(next, Floor::waiting))
            }
            LotMeasure::SegmentQueuePerTool => match &self.data.step(lot).queue_time {
                Some(segment) => {
                    let route = &self.data.dataset.products[lot.product.index()].steps;
                    route[lot.step.index() + 1..=segment.until.index()]
                        .iter()
                        .map(|step| self.per_tool(step, Floor::in_queue_time))
                        .fold(0.0, f64::max)
                }
                None => 0.0,
            },
        }
    }

    /// The lots that `count` counts at the tool group of `step`, per tool.
    fn per_tool(&self, step: &StepSpec, count: fn(&Floor, usize) -> u32) -> f64 {
        let group = step.tool_group.index();
        f64::from(count(self.floor, group)) / self.data.dataset.tool_groups[group].tools.len() as f64
    }

    /// The value for one measure of the tool, choosing among the lots of `queue`.
    fn tool_measure(&self, measure: ToolMeasure, queue: &[Waiting]) -> f64 {
        match measure {
            ToolMeasure::QueueLots => queue.len() as f64,
            ToolMeasure::SetupRun => f64::from(self.offer.run),
            ToolMeasure::Batching => f64::from(u8::from(!self.data.dataset.tool_groups[self.group].batching.is_empty())),
        }
    }

    /// The first lot (in rank order) whose compatible lots, added in rank
    /// order up to the maximum batch size, reach the minimum batch size.
    fn batch(&self, ranked: &[Candidate], criteria: &[BatchCriterion]) -> Option<Selection> {
        let mut tried: Vec<&Lot> = Vec::new();
        for leader in ranked.iter().map(|candidate| &candidate.waiting.lot) {
            if tried.iter().any(|lot| self.compatible(lot, leader, criteria)) {
                continue;
            }
            tried.push(leader);
            let size = self.data.step(leader).batch.expect("batching steps have a batch size");
            let mut wafers = 0;
            let mut batch = Vec::new();
            for candidate in ranked {
                let lot = &candidate.waiting.lot;
                if self.compatible(leader, lot, criteria) && wafers + lot.wafers <= size.max {
                    wafers += lot.wafers;
                    batch.push(candidate.index);
                }
            }
            if wafers >= size.min {
                return Some(Selection::Batch(batch));
            }
        }
        None
    }

    fn compatible(&self, a: &Lot, b: &Lot, criteria: &[BatchCriterion]) -> bool {
        let routes = &self.data.routes;
        let (route_a, route_b) = (&routes[a.product.index()], &routes[b.product.index()]);
        criteria.iter().all(|criterion| match criterion {
            BatchCriterion::SameRouteStep => route_a.route_id == route_b.route_id && a.step == b.step,
            BatchCriterion::SameProductFamily => route_a.family_id == route_b.family_id,
            BatchCriterion::SameStepName => {
                route_a.step_name_ids[a.step.index()] == route_b.step_name_ids[b.step.index()]
            }
        })
    }

    /// The value of `lot` for one ranking criterion; smaller ranks first.
    fn value(&self, rank: Rank, lot: &Lot) -> Value {
        let now = self.now;
        match rank {
            Rank::Priority => Value::integer(-i128::from(lot.priority)),
            Rank::LeastSetup => Value::time(self.setup_time(lot)),
            Rank::Fifo => Value::time(lot.arrived),
            Rank::CriticalRatio => {
                let remaining = self.data.remaining_raw_time(lot, self.data.step_count(lot));
                Value::ratio(lot.due - now, remaining)
            }
            // CQT study, eq. 1: inside a segment, the time left until the
            // latest start of the exit step relative to the processing time
            // up to and including the exit step; once late, scaled by it.
            Rank::QueueTimeCriticalRatio => lot.queue_time.map_or(Value::MISSING, |window| {
                let processing = self.data.remaining_raw_time(lot, window.until.index() + 1);
                let left = window.deadline() - now;
                if left > SimTime::ZERO {
                    Value::ratio(left, processing)
                } else {
                    Value::integer(i128::from(left.as_milliseconds()) * i128::from(processing.as_milliseconds()))
                }
            }),
            // CQT study, eq. 6: the latest start of the step within the segment.
            Rank::QueueTimeSlack => lot.queue_time.map_or(Value::MISSING, |window| {
                let share = self.data.routes[lot.product.index()].slack[lot.step.index()];
                share.map_or(Value::MISSING, |share| Value::time(window.opened + share.latest_start(lot.wafers)))
            }),
        }
    }
}

/// A ranking value: an exact fraction `numerator / denominator` with a
/// positive denominator, or missing, which ranks after every value.
#[derive(Clone, Copy, Debug)]
struct Value(Option<(i128, i128)>);

impl Value {
    const MISSING: Value = Value(None);

    fn integer(value: i128) -> Value {
        Value(Some((value, 1)))
    }

    fn time(time: SimTime) -> Value {
        Value::integer(i128::from(time.as_milliseconds()))
    }

    fn ratio(numerator: SimTime, denominator: SimTime) -> Value {
        assert!(denominator > SimTime::ZERO, "ratio with a non-positive denominator");
        Value(Some((i128::from(numerator.as_milliseconds()), i128::from(denominator.as_milliseconds()))))
    }
}

impl Ord for Value {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.0, other.0) {
            (Some((a, b)), Some((c, d))) => (a * d).cmp(&(c * b)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }
    }
}

impl PartialOrd for Value {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Equal fractions are equal values, whatever their terms.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Value {}
