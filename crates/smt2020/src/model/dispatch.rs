//! Lot selection for a tool: ranking, setup avoidance and batch formation.

use std::cmp::Ordering;

use des_engine::SimTime;

use super::FabData;
use crate::dataset::{BatchCriterion, Rank, Rule, SetupId};
use crate::lot::Lot;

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

/// The lots a tool takes, as positions in the queue.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Selection {
    Lot(usize),
    Batch(Vec<usize>),
}

/// Selection of the next job for one tool of a tool group at time `now`.
pub(crate) struct Selector<'a> {
    data: &'a FabData,
    group: usize,
    tool: u32,
    offer: Offer,
    now: SimTime,
    /// With setup avoidance (`rule_LSSU`): the tool has not yet processed
    /// the minimum run of lots its setup requires.
    in_minimum_run: bool,
}

impl<'a> Selector<'a> {
    pub fn new(data: &'a FabData, group: usize, tool: u32, offer: Offer, now: SimTime) -> Self {
        let in_minimum_run = data.dataset.tool_groups[group].rule == Rule::MinimumRun
            && offer.setup.is_some_and(|setup| data.dataset.min_runs.get(&setup).is_some_and(|&min| offer.run < min));
        Selector { data, group, tool, offer, now, in_minimum_run }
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
    /// that reaches the minimum batch size.
    pub fn select(&self, queue: &[Waiting]) -> Option<Selection> {
        let spec = &self.data.dataset.tool_groups[self.group];
        let candidates = queue.iter().enumerate().filter(|(_, waiting)| self.eligible(&waiting.lot));
        if spec.batching.is_empty() {
            let (index, _) = candidates.min_by(|(_, a), (_, b)| self.compare(a, b))?;
            return Some(Selection::Lot(index));
        }
        let mut ranked: Vec<(usize, &Waiting)> = candidates.collect();
        ranked.sort_by(|(_, a), (_, b)| self.compare(a, b));
        self.batch(&ranked, &spec.batching)
    }

    fn keeps_setup(&self, lot: &Lot) -> bool {
        self.data.setup_time(self.offer.setup, self.data.step(lot)).is_none()
    }

    /// Lexicographic comparison by the tool group's ranking criteria, then by
    /// arrival. A criterion is evaluated only while the earlier ones tie.
    fn compare(&self, a: &Waiting, b: &Waiting) -> Ordering {
        self.data.ranks[self.group]
            .iter()
            .map(|&rank| self.value(rank, &a.lot).cmp(&self.value(rank, &b.lot)))
            .find(|ordering| ordering.is_ne())
            .unwrap_or(Ordering::Equal)
            .then(a.seq.cmp(&b.seq))
    }

    /// The first lot (in rank order) whose compatible lots, added in rank
    /// order up to the maximum batch size, reach the minimum batch size.
    fn batch(&self, ranked: &[(usize, &Waiting)], criteria: &[BatchCriterion]) -> Option<Selection> {
        let mut tried: Vec<&Lot> = Vec::new();
        for (_, leader) in ranked {
            if tried.iter().any(|lot| self.compatible(lot, &leader.lot, criteria)) {
                continue;
            }
            tried.push(&leader.lot);
            let size = self.data.step(&leader.lot).batch.expect("batching steps have a batch size");
            let mut wafers = 0;
            let mut batch = Vec::new();
            for &(index, waiting) in ranked {
                let lot = &waiting.lot;
                if self.compatible(&leader.lot, lot, criteria) && wafers + lot.wafers <= size.max {
                    wafers += lot.wafers;
                    batch.push(index);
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
