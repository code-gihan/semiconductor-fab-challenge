use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;

use des_engine::SimTime;
use devs::{Atomic, Outbox, Port};

use super::{FabData, FabMessage};
use crate::lot::Lot;
use crate::times;

/// Output port: released lots.
pub(crate) const OUT: Port = 0;

/// Generator of all lot releases in time order. Repeated orders release
/// their k-th lot `(k - 1)·every` after the first one, with the due date
/// shifted by the same amount, at most 2^32 - 1 lots per order; initial WIP
/// is released at time zero.
pub(crate) struct Release {
    data: Arc<FabData>,
    now: SimTime,
    /// Next release of each order that has releases left: (time, order, repetition).
    upcoming: BinaryHeap<Reverse<(SimTime, u32, u32)>>,
}

impl Release {
    pub fn new(data: Arc<FabData>) -> Self {
        let upcoming = (0..data.dataset.orders.len() as u32)
            .map(|order| Reverse((Self::shift(&data, order, 1).max(SimTime::ZERO), order, 1)))
            .collect();
        Release { data, now: SimTime::ZERO, upcoming }
    }

    /// Offset of the `repetition`-th release of `order` from its first release.
    fn shift(data: &FabData, order: u32, repetition: u32) -> SimTime {
        let order = &data.dataset.orders[order as usize];
        let every = order.repeat.as_ref().map_or(SimTime::ZERO, |repeat| repeat.every);
        order.start + times(every, i64::from(repetition - 1))
    }

    fn lot(&self, release: SimTime, order: u32, repetition: u32) -> Lot {
        let spec = &self.data.dataset.orders[order as usize];
        let shift = Self::shift(&self.data, order, repetition) - spec.start;
        Lot {
            product: spec.product,
            priority: spec.priority,
            wafers: spec.wafers,
            start: spec.start + shift,
            due: spec.due + shift,
            step: spec.step,
            location: None,
            step_started: release,
            arrived: release,
            processing: Default::default(),
            raw_time: SimTime::ZERO,
            queue_time: None,
            dedications: Default::default(),
        }
    }
}

impl Atomic<FabMessage> for Release {
    fn time_advance(&self) -> Option<SimTime> {
        self.upcoming.peek().map(|Reverse((time, _, _))| *time - self.now)
    }

    fn output(&self, outbox: &mut Outbox<FabMessage>) {
        if let Some(&Reverse((time, order, repetition))) = self.upcoming.peek() {
            outbox.send(OUT, FabMessage::Lot(self.lot(time, order, repetition)));
        }
    }

    fn internal_transition(&mut self, now: SimTime) {
        self.now = now;
        let Some(Reverse((_, order, repetition))) = self.upcoming.pop() else { return };
        let repeat = self.data.dataset.orders[order as usize].repeat.as_ref();
        let count = repeat.map_or(1, |repeat| repeat.count.unwrap_or(u32::MAX));
        if repetition < count {
            let next = Self::shift(&self.data, order, repetition + 1).max(now);
            self.upcoming.push(Reverse((next, order, repetition + 1)));
        }
    }

    fn external_transition(&mut self, _: SimTime, _: SimTime, _: Port, _: FabMessage) {
        unreachable!("Release has no input ports");
    }
}
