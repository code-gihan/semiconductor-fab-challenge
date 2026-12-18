use std::collections::BTreeMap;

use des_engine::SimTime;
use devs::{Atomic, Outbox, Port};

use super::{FabData, FabMessage, Record};
use crate::dataset::ProductId;

/// Input port: observations from the MES.
pub(crate) const IN: Port = 0;

/// Experimental frame: accumulates the lot observations behind the KPIs.
///
/// All statistics are cumulative from time zero, except the WIP and the
/// segments open past their deadline, which are counts at one time; the
/// statistics of a window (e.g. after warm-up) are the difference of two
/// snapshots. Times are summed exactly in integer milliseconds.
pub(crate) struct Transducer {
    now: SimTime,
    /// Lot statistics by product and priority.
    pub lots: BTreeMap<(ProductId, u32), LotStatistics>,
    /// Critical queue time segments closed, by product.
    closed: Vec<QueueTimeCounts>,
    /// The deadlines of the open critical queue time segments by product,
    /// each with the number of lots that have it.
    open: Vec<BTreeMap<SimTime, u32>>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct LotStatistics {
    pub released: u64,
    pub completed: u64,
    pub on_time: u64,
    pub cycle_time: i128,
    pub cycle_time_squared: i128,
    /// Sum of the completed lots' flow factors (cycle time over raw processing time).
    pub flow_factor: f64,
    /// Lots in the fab and the time integral of that number (lot·ms).
    pub wip: i64,
    pub wip_integral: i128,
}

impl LotStatistics {
    /// Adds the counts of `other`; the current WIP is not a count and stays.
    pub fn add(&mut self, other: &LotStatistics) {
        self.released += other.released;
        self.completed += other.completed;
        self.on_time += other.on_time;
        self.cycle_time += other.cycle_time;
        self.cycle_time_squared += other.cycle_time_squared;
        self.flow_factor += other.flow_factor;
        self.wip_integral += other.wip_integral;
    }

    /// The counts since `start`, an earlier state of the same statistics.
    pub fn since(&self, start: &LotStatistics) -> LotStatistics {
        LotStatistics {
            released: self.released - start.released,
            completed: self.completed - start.completed,
            on_time: self.on_time - start.on_time,
            cycle_time: self.cycle_time - start.cycle_time,
            cycle_time_squared: self.cycle_time_squared - start.cycle_time_squared,
            flow_factor: self.flow_factor - start.flow_factor,
            wip: self.wip,
            wip_integral: self.wip_integral - start.wip_integral,
        }
    }
}

/// Critical queue time segments of a product (CQT study, section 4.3).
///
/// A segment closes when its exit step starts processing. One that is still
/// open past its deadline is violated already, by the time since the
/// deadline so far, so that holding a late lot for good does not hide its
/// violation.
#[derive(Clone, Debug, Default)]
pub(crate) struct QueueTimeStatistics {
    /// Segments closed: a count since time zero.
    pub closed: QueueTimeCounts,
    /// Segments open past their deadline: like the WIP, a count at one time.
    pub overdue: QueueTimeCounts,
}

impl QueueTimeStatistics {
    /// The statistics since `start`, an earlier state of the same statistics.
    pub fn since(&self, start: &QueueTimeStatistics) -> QueueTimeStatistics {
        QueueTimeStatistics { closed: self.closed.since(&start.closed), overdue: self.overdue.clone() }
    }

    /// The segments counted: those closed and those open past their
    /// deadline. A window so counts each segment once: in the window it
    /// closed in, or at the window's end if it is open past its deadline then.
    pub fn counted(&self) -> QueueTimeCounts {
        let (closed, overdue) = (&self.closed, &self.overdue);
        QueueTimeCounts {
            segments: closed.segments + overdue.segments,
            violated: closed.violated + overdue.violated,
            violated_by: std::array::from_fn(|i| closed.violated_by[i] + overdue.violated_by[i]),
            violation: closed.violation + overdue.violation,
            earliness: closed.earliness + overdue.earliness,
        }
    }
}

/// Critical queue time segments, those violated, and the summed violations
/// and earliness, a segment on time adding no violation and a late one no
/// earliness.
#[derive(Clone, Debug, Default)]
pub(crate) struct QueueTimeCounts {
    pub segments: u64,
    pub violated: u64,
    /// Violations longer than [`VIOLATION_THRESHOLDS`].
    pub violated_by: [u64; 3],
    pub violation: i128,
    pub earliness: i128,
}

impl QueueTimeCounts {
    /// Counts a segment whose exit step starts processing `late` after its
    /// deadline; a negative `late` is early.
    fn count(&mut self, late: SimTime) {
        self.segments += 1;
        if late > SimTime::ZERO {
            self.violated += 1;
            self.violation += i128::from(late.as_milliseconds());
            for (count, threshold) in self.violated_by.iter_mut().zip(VIOLATION_THRESHOLDS) {
                *count += u64::from(late > threshold);
            }
        } else {
            self.earliness -= i128::from(late.as_milliseconds());
        }
    }

    /// The counts since `start`, an earlier state of the same counts.
    fn since(&self, start: &QueueTimeCounts) -> QueueTimeCounts {
        QueueTimeCounts {
            segments: self.segments - start.segments,
            violated: self.violated - start.violated,
            violated_by: std::array::from_fn(|i| self.violated_by[i] - start.violated_by[i]),
            violation: self.violation - start.violation,
            earliness: self.earliness - start.earliness,
        }
    }
}

pub(crate) const VIOLATION_THRESHOLDS: [SimTime; 3] = [SimTime::from_hours(1), SimTime::from_hours(2), SimTime::from_hours(4)];

impl Transducer {
    pub fn new(data: &FabData) -> Self {
        let products = data.dataset.products.len();
        Transducer {
            now: SimTime::ZERO,
            lots: BTreeMap::new(),
            closed: vec![QueueTimeCounts::default(); products],
            open: vec![BTreeMap::new(); products],
        }
    }

    /// The critical queue time statistics by product as of `now`: a segment
    /// open past its deadline is violated by the time since.
    pub fn queue_times_at(&self, now: SimTime) -> Vec<QueueTimeStatistics> {
        let overdue = |open: &BTreeMap<SimTime, u32>| {
            let mut overdue = QueueTimeCounts::default();
            for (&deadline, &lots) in open.range(..now) {
                for _ in 0..lots {
                    overdue.count(now - deadline);
                }
            }
            overdue
        };
        self.closed
            .iter()
            .zip(&self.open)
            .map(|(closed, open)| QueueTimeStatistics { closed: closed.clone(), overdue: overdue(open) })
            .collect()
    }

    /// The lot statistics as of `now`, with the WIP integrals brought up to date.
    pub fn lots_at(&self, now: SimTime) -> BTreeMap<(ProductId, u32), LotStatistics> {
        let elapsed = i128::from((now - self.now).as_milliseconds());
        let at_now = |statistics: &LotStatistics| LotStatistics {
            wip_integral: statistics.wip_integral + i128::from(statistics.wip) * elapsed,
            ..statistics.clone()
        };
        self.lots.iter().map(|(key, statistics)| (*key, at_now(statistics))).collect()
    }

    fn advance(&mut self, now: SimTime) {
        let elapsed = i128::from((now - self.now).as_milliseconds());
        for statistics in self.lots.values_mut() {
            statistics.wip_integral += i128::from(statistics.wip) * elapsed;
        }
        self.now = now;
    }
}

impl Atomic<FabMessage> for Transducer {
    fn time_advance(&self) -> Option<SimTime> {
        None
    }

    fn output(&self, _outbox: &mut Outbox<FabMessage>) {}

    fn internal_transition(&mut self, _now: SimTime) {}

    fn external_transition(&mut self, now: SimTime, _elapsed: SimTime, _port: Port, message: FabMessage) {
        self.advance(now);
        let FabMessage::Record(record) = message else { unreachable!("Transducer receives records only") };
        match record {
            Record::Released { product, priority } => {
                let statistics = self.lots.entry((product, priority)).or_default();
                statistics.released += 1;
                statistics.wip += 1;
            }
            Record::Completed(lot) => {
                let cycle_time = i128::from((now - lot.start).as_milliseconds());
                let statistics = self.lots.entry((lot.product, lot.priority)).or_default();
                statistics.wip -= 1;
                statistics.completed += 1;
                statistics.on_time += u64::from(now <= lot.due);
                statistics.cycle_time += cycle_time;
                statistics.cycle_time_squared += cycle_time * cycle_time;
                statistics.flow_factor += cycle_time as f64 / lot.raw_time.as_milliseconds() as f64;
            }
            Record::QueueTimeOpened { product, window } => {
                *self.open[product.index()].entry(window.deadline()).or_default() += 1;
            }
            Record::QueueTimeClosed { product, window, started } => {
                let (open, deadline) = (&mut self.open[product.index()], window.deadline());
                let lots = open.get_mut(&deadline).expect("a segment closes after it opened");
                *lots -= 1;
                if *lots == 0 {
                    open.remove(&deadline);
                }
                self.closed[product.index()].count(started - deadline);
            }
        }
    }
}
