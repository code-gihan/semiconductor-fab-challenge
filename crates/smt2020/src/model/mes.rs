use std::sync::Arc;

use des_engine::SimTime;
use devs::{Atomic, Outbox, Port};

use super::{FabData, FabMessage, Record, streams};
use crate::dataset::StepIndex;
use crate::lot::{Lot, QueueTimeWindow};
use crate::random::Random;

/// Input port: lots released into the fab.
pub(crate) const RELEASED: Port = 0;
/// Input port: lots that finished a step on a tool.
pub(crate) const FINISHED: Port = 1;
/// Output port: lots to move to the tool group of their next step.
pub(crate) const MOVE: Port = 0;
/// Output port: observations for the transducer.
pub(crate) const RECORD: Port = 1;

/// Manufacturing execution system: tracks each lot along its route.
///
/// When a lot finished a step, the MES opens the critical queue time segment
/// that starts there (the tool closed the one that ends there when it started
/// processing the lot) and saves a lot-to-lens dedication. The lot is then
/// reworked with the step's rework probability (returning to the rework
/// step), or proceeds to the next step; steps are skipped with the complement
/// of their sampling probability, and a lot past its last step is complete. Decisions take no time, so the
/// model answers every input in a transient state (`ta = 0`).
///
/// The MES also keeps the cycle time statistics of every step, which give
/// the local flow factors.
pub(crate) struct Mes {
    data: Arc<FabData>,
    random: Random,
    pending: Vec<(Port, FabMessage)>,
    steps: Vec<Vec<StepStatistics>>,
}

/// Lots that finished a step of a product, with their summed cycle time
/// (from leaving the previous step) and summed raw processing time.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StepStatistics {
    pub lots: u64,
    pub cycle_time: i128,
    pub raw_time: i128,
}

impl StepStatistics {
    /// The counts since `start`, an earlier state of the same statistics.
    pub fn since(&self, start: &StepStatistics) -> StepStatistics {
        StepStatistics {
            lots: self.lots - start.lots,
            cycle_time: self.cycle_time - start.cycle_time,
            raw_time: self.raw_time - start.raw_time,
        }
    }
}

impl Mes {
    pub fn new(data: Arc<FabData>, seed: u64) -> Self {
        let steps = data.dataset.products.iter().map(|product| vec![Default::default(); product.steps.len()]).collect();
        Mes { data, random: Random::new(seed, streams::MES), pending: Vec::new(), steps }
    }

    pub fn steps(&self) -> &[Vec<StepStatistics>] {
        &self.steps
    }

    fn finish_step(&mut self, now: SimTime, mut lot: Lot) {
        let step = self.data.step(&lot);
        if let Some(segment) = &step.queue_time {
            // Segments do not overlap (the dataset checks it), so none is open.
            debug_assert!(lot.queue_time.is_none(), "a segment opens inside another");
            let (from, until, limit) = (lot.step, segment.until, segment.limit);
            let window = QueueTimeWindow { from, until, opened: lot.processing.finish, limit };
            lot.queue_time = Some(window);
            let opened = Record::QueueTimeOpened { product: lot.product, window };
            self.pending.push((RECORD, FabMessage::Record(opened)));
        }
        if let Some(target) = step.save_tool_for {
            lot.dedications.save(target, lot.processing.tool);
        }
        let statistics = &mut self.steps[lot.product.index()][lot.step.index()];
        statistics.lots += 1;
        statistics.cycle_time += i128::from((now - lot.step_started).as_milliseconds());
        let raw_time = self.data.step_raw_time(&lot);
        statistics.raw_time += i128::from(raw_time.as_milliseconds());
        lot.raw_time += raw_time;
        match self.next_step(&lot) {
            Some(step) => {
                lot.step = step;
                lot.step_started = now;
                self.pending.push((MOVE, FabMessage::Lot(lot)));
            }
            None => self.pending.push((RECORD, FabMessage::Record(Record::Completed(lot)))),
        }
    }

    fn next_step(&mut self, lot: &Lot) -> Option<StepIndex> {
        let steps = &self.data.dataset.products[lot.product.index()].steps;
        let mut next = match &steps[lot.step.index()].rework {
            Some(rework) if self.random.chance(rework.probability) => rework.step.index(),
            _ => lot.step.index() + 1,
        };
        while next < steps.len() && !self.random.chance(steps[next].sampling) {
            next += 1;
        }
        (next < steps.len()).then(|| StepIndex::new(next))
    }
}

impl Atomic<FabMessage> for Mes {
    fn time_advance(&self) -> Option<SimTime> {
        (!self.pending.is_empty()).then_some(SimTime::ZERO)
    }

    fn output(&self, outbox: &mut Outbox<FabMessage>) {
        for (port, message) in &self.pending {
            outbox.send(*port, message.clone());
        }
    }

    fn internal_transition(&mut self, _now: SimTime) {
        self.pending.clear();
    }

    fn external_transition(&mut self, now: SimTime, _elapsed: SimTime, port: Port, message: FabMessage) {
        let FabMessage::Lot(lot) = message else { unreachable!("Mes receives lots only") };
        if port == FINISHED {
            self.finish_step(now, lot);
        } else {
            let released = Record::Released { product: lot.product, priority: lot.priority };
            self.pending.push((RECORD, FabMessage::Record(released)));
            self.pending.push((MOVE, FabMessage::Lot(lot)));
        }
    }
}
