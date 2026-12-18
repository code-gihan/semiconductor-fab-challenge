//! Pending event sets (SharpSim `IEventList` and its implementations).
//!
//! Every implementation orders entries by [`EventId`]: time first, then insertion order. All three
//! therefore hand back exactly the same sequence, and events due at the same time come back
//! first-in, first-out.

mod mlist;
mod multi_tier;
mod sorted;

pub use mlist::MListEventList;
pub use multi_tier::MultiTierMListEventList;
pub use sorted::EventList;

use std::collections::VecDeque;

use crate::time::SimTime;

/// Identifies one scheduled entry: the time it is due and the order it was added in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventId {
    time: SimTime,
    seq: u64,
}

impl EventId {
    /// `seq` must be unique within one pending event set.
    pub const fn new(time: SimTime, seq: u64) -> Self {
        Self { time, seq }
    }

    pub const fn time(self) -> SimTime {
        self.time
    }

    pub const fn seq(self) -> u64 {
        self.seq
    }
}

/// Holds scheduled items and hands them back in time order (SharpSim `IEventList`).
pub trait PendingEventSet<T> {
    /// Number of items waiting.
    fn count(&self) -> usize;

    /// Adds an item due at `time`.
    fn add(&mut self, time: SimTime, item: T) -> EventId;

    /// Removes and returns the earliest item.
    fn retrieve_next(&mut self) -> Option<(EventId, T)>;

    /// Removes the item with this id, if it is still waiting.
    fn remove(&mut self, id: EventId) -> Option<T>;
}

type Entry<T> = (EventId, T);

/// Hands out the [`EventId`]s of one pending event set.
#[derive(Debug, Default)]
struct IdSequence(u64);

impl IdSequence {
    fn next(&mut self, time: SimTime) -> EventId {
        let id = EventId::new(time, self.0);
        self.0 += 1;
        id
    }
}

/// Entry time in seconds, the unit the bucket widths are measured in.
fn seconds<T>(entry: &Entry<T>) -> f64 {
    entry.0.time.to_second()
}

/// Index of the bucket of width `width` starting at `base` that holds time `t`.
/// Times before `base` give 0, and times past the last representable index saturate.
fn bucket_of(t: f64, base: f64, width: f64) -> usize {
    ((t - base) / width) as usize
}

fn insert_sorted<T>(entries: &mut VecDeque<Entry<T>>, entry: Entry<T>) {
    let index = entries.partition_point(|(id, _)| *id < entry.0);
    entries.insert(index, entry);
}

fn remove_sorted<T>(entries: &mut VecDeque<Entry<T>>, id: EventId) -> Option<T> {
    let index = entries.binary_search_by_key(&id, |(other, _)| *other).ok()?;
    entries.remove(index).map(|(_, item)| item)
}

fn remove_unsorted<T>(entries: &mut Vec<Entry<T>>, id: EventId) -> Option<T> {
    let index = entries.iter().position(|(other, _)| *other == id)?;
    Some(entries.swap_remove(index).1)
}

fn sort<T>(entries: &mut VecDeque<Entry<T>>) {
    entries
        .make_contiguous()
        .sort_unstable_by_key(|(id, _)| *id);
}

/// Earliest and latest time among `entries`, in seconds.
fn time_range<T>(entries: &[Entry<T>]) -> (f64, f64) {
    entries
        .iter()
        .map(seconds)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), t| {
            (min.min(t), max.max(t))
        })
}
