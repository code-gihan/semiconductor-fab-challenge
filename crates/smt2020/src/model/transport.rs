use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::Arc;

use des_engine::SimTime;
use devs::{Atomic, Outbox, Port};

use super::{FabData, FabMessage, streams};
use crate::lot::Lot;
use crate::random::Random;

/// Input port: lots to move to the tool group of `lot.step`.
pub(crate) const IN: Port = 0;

/// Output port delivering lots to tool group `group`.
pub(crate) fn to_tool_group(group: usize) -> Port {
    group as Port
}

/// Material handling as a travel delay between locations (`fromto.txt`).
/// Pairs without an entry, and lots without a location yet, travel in no
/// time. An AMHS model can replace this model behind the same ports.
pub(crate) struct Transport {
    data: Arc<FabData>,
    now: SimTime,
    random: Random,
    moves: u64,
    in_transit: BinaryHeap<Transit>,
}

struct Transit {
    arrival: SimTime,
    sequence: u64,
    group: usize,
    lot: Lot,
}

impl Transit {
    fn key(&self) -> (SimTime, u64) {
        (self.arrival, self.sequence)
    }
}

impl PartialEq for Transit {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Transit {}

impl PartialOrd for Transit {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Transit {
    /// Reversed, so that the max-heap yields the earliest arrival first.
    fn cmp(&self, other: &Self) -> Ordering {
        other.key().cmp(&self.key())
    }
}

impl Transport {
    pub fn new(data: Arc<FabData>, seed: u64) -> Self {
        let random = Random::new(seed, streams::TRANSPORT);
        Transport { data, now: SimTime::ZERO, random, moves: 0, in_transit: BinaryHeap::new() }
    }
}

impl Atomic<FabMessage> for Transport {
    fn time_advance(&self) -> Option<SimTime> {
        self.in_transit.peek().map(|transit| transit.arrival - self.now)
    }

    fn output(&self, outbox: &mut Outbox<FabMessage>) {
        if let Some(transit) = self.in_transit.peek() {
            outbox.send(to_tool_group(transit.group), FabMessage::Lot(transit.lot.clone()));
        }
    }

    fn internal_transition(&mut self, now: SimTime) {
        self.now = now;
        self.in_transit.pop();
    }

    fn external_transition(&mut self, now: SimTime, _elapsed: SimTime, _port: Port, message: FabMessage) {
        self.now = now;
        let FabMessage::Lot(mut lot) = message else { unreachable!("Transport receives lots only") };
        let group = self.data.step(&lot).tool_group.index();
        let destination = self.data.dataset.tool_groups[group].location;
        let lane = lot.location.and_then(|origin| self.data.dataset.transport.get(&(origin, destination)));
        let travel = lane.map_or(SimTime::ZERO, |&time| self.random.sample(time));
        lot.location = Some(destination);
        self.moves += 1;
        self.in_transit.push(Transit { arrival: now + travel, sequence: self.moves, group, lot });
    }
}
