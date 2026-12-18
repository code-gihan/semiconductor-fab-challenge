use std::collections::VecDeque;

use super::{Entry, EventId, IdSequence, PendingEventSet, insert_sorted, remove_sorted};
use crate::time::SimTime;

/// One list kept in time order (SharpSim `EventList`): insert O(n), pop O(1).
/// Simple and easy to inspect; best for small queues and debugging.
#[derive(Debug)]
pub struct EventList<T> {
    entries: VecDeque<Entry<T>>,
    ids: IdSequence,
}

impl<T> EventList<T> {
    pub fn new() -> Self {
        Self {
            entries: VecDeque::new(),
            ids: IdSequence::default(),
        }
    }
}

impl<T> Default for EventList<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> PendingEventSet<T> for EventList<T> {
    fn count(&self) -> usize {
        self.entries.len()
    }

    fn add(&mut self, time: SimTime, item: T) -> EventId {
        let id = self.ids.next(time);
        insert_sorted(&mut self.entries, (id, item));
        id
    }

    fn retrieve_next(&mut self) -> Option<(EventId, T)> {
        self.entries.pop_front()
    }

    fn remove(&mut self, id: EventId) -> Option<T> {
        remove_sorted(&mut self.entries, id)
    }
}
