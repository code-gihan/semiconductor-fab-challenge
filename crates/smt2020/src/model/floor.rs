use std::cell::Cell;

use crate::lot::Lot;

/// What every tool group can read about the queues of the others, as an MES
/// database gives it: the lots waiting at each tool group, and how many of
/// them are inside a critical queue time segment. The tool groups keep it as
/// lots arrive and leave; one simulation runs on one thread.
pub(crate) struct Floor {
    groups: Vec<Queue>,
}

#[derive(Clone, Default)]
struct Queue {
    waiting: Cell<u32>,
    in_queue_time: Cell<u32>,
}

impl Floor {
    pub fn new(groups: usize) -> Floor {
        Floor { groups: vec![Queue::default(); groups] }
    }

    /// `lot` waits at `group` from now on.
    pub fn arrive(&self, group: usize, lot: &Lot) {
        self.count(group, lot, |count| count + 1);
    }

    /// `lot` no longer waits at `group`.
    pub fn leave(&self, group: usize, lot: &Lot) {
        self.count(group, lot, |count| count - 1);
    }

    fn count(&self, group: usize, lot: &Lot, change: impl Fn(u32) -> u32) {
        let queue = &self.groups[group];
        queue.waiting.set(change(queue.waiting.get()));
        if lot.queue_time.is_some() {
            queue.in_queue_time.set(change(queue.in_queue_time.get()));
        }
    }

    /// The lots waiting at `group`.
    pub fn waiting(&self, group: usize) -> u32 {
        self.groups[group].waiting.get()
    }

    /// The lots waiting at `group` inside a critical queue time segment.
    pub fn in_queue_time(&self, group: usize) -> u32 {
        self.groups[group].in_queue_time.get()
    }
}
