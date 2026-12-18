use std::collections::VecDeque;

use super::{
    Entry, EventId, IdSequence, PendingEventSet, bucket_of, insert_sorted, remove_sorted,
    remove_unsorted, seconds, sort, time_range,
};
use crate::time::SimTime;

const DEFAULT_BUCKET_COUNT: usize = 128;
/// Bucket width = α × average gap between events, so a bucket holds about α events.
const WIDTH_ALPHA: f64 = 2.0;
/// Entries collected in the sorted current list before the buckets are first laid out.
const BOOTSTRAP_THRESHOLD: usize = 32;

/// Two-tier pending event set, MList (Goh & Thng, 2003) (SharpSim `MListEventList`).
///
/// - Current list: sorted, drained from the front.
/// - `N` buckets: split `[base, base + N·W)` into equal, unsorted slices; a bucket is sorted only
///   when it becomes the current list.
/// - Overflow: entries past the last bucket, laid out again once every bucket is drained.
///
/// Insert is O(1) amortized and pop is O(bucket size).
#[derive(Debug)]
pub struct MListEventList<T> {
    current: VecDeque<Entry<T>>,
    buckets: Vec<Vec<Entry<T>>>,
    overflow: Vec<Entry<T>>,
    active_bucket: usize,
    bucket_width: f64,
    bucket_base: f64,
    bucketized: bool,
    count: usize,
    ids: IdSequence,
}

impl<T> MListEventList<T> {
    pub fn new() -> Self {
        Self::with_bucket_count(DEFAULT_BUCKET_COUNT)
    }

    /// # Panics
    /// If `bucket_count` is zero.
    pub fn with_bucket_count(bucket_count: usize) -> Self {
        assert!(bucket_count > 0, "MListEventList needs at least one bucket");
        Self {
            current: VecDeque::new(),
            buckets: (0..bucket_count).map(|_| Vec::new()).collect(),
            overflow: Vec::new(),
            active_bucket: 0,
            bucket_width: 0.0,
            bucket_base: 0.0,
            bucketized: false,
            count: 0,
            ids: IdSequence::default(),
        }
    }

    /// Lays out the buckets from the sorted current list, with the width taken from its samples:
    /// W = α · (t_max − t_min) / (n − 1). The earliest entries stay in the current list.
    fn bucketize(&mut self) {
        let remaining = self.current.len();
        if remaining < 2 {
            return;
        }
        let span = seconds(&self.current[remaining - 1]) - seconds(&self.current[0]);
        if span <= 0.0 {
            return;
        }

        let n = self.buckets.len();
        self.bucket_width = WIDTH_ALPHA * span / (remaining - 1) as f64;
        let keep = (n / 4).min(remaining / 2).max(1);
        self.bucket_base = seconds(&self.current[keep - 1]);
        self.active_bucket = 0;

        for entry in self.current.split_off(keep) {
            self.place_in_buckets(entry);
        }
        self.bucketized = true;
    }

    /// Once every bucket is drained, lays the overflow out over the buckets again, with a new
    /// width when the overflow has a time spread (otherwise the previous width is kept).
    fn rebucketize(&mut self) {
        let (t_min, t_max) = time_range(&self.overflow);
        let span = t_max - t_min;
        if self.overflow.len() > 1 && span > 0.0 {
            self.bucket_width = WIDTH_ALPHA * span / (self.overflow.len() - 1) as f64;
        }
        self.bucket_base = t_min;
        self.active_bucket = 0;

        for entry in std::mem::take(&mut self.overflow) {
            self.place_in_buckets(entry);
        }
    }

    /// Puts an entry due at or after `bucket_base` into its bucket, or into the overflow.
    fn place_in_buckets(&mut self, entry: Entry<T>) {
        let index = bucket_of(seconds(&entry), self.bucket_base, self.bucket_width);
        self.push_to_bucket(index, entry);
    }

    /// Puts an entry into bucket `index`, or into the overflow when it lies past the last bucket.
    fn push_to_bucket(&mut self, index: usize, entry: Entry<T>) {
        match self.buckets.get_mut(index) {
            Some(bucket) => bucket.push(entry),
            None => self.overflow.push(entry),
        }
    }
}

impl<T> Default for MListEventList<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> PendingEventSet<T> for MListEventList<T> {
    fn count(&self) -> usize {
        self.count
    }

    fn add(&mut self, time: SimTime, item: T) -> EventId {
        let id = self.ids.next(time);
        let entry = (id, item);
        self.count += 1;

        if !self.bucketized {
            insert_sorted(&mut self.current, entry);
            if self.current.len() >= BOOTSTRAP_THRESHOLD {
                self.bucketize();
            }
            return id;
        }

        let t = time.to_second();
        let index = bucket_of(t, self.bucket_base, self.bucket_width);
        if t < self.bucket_base || index < self.active_bucket {
            // Due before the first bucket still waiting: it belongs with the current list.
            insert_sorted(&mut self.current, entry);
        } else {
            self.push_to_bucket(index, entry);
        }
        id
    }

    fn retrieve_next(&mut self) -> Option<(EventId, T)> {
        if self.count == 0 {
            return None;
        }
        loop {
            if let Some(entry) = self.current.pop_front() {
                self.count -= 1;
                return Some(entry);
            }

            let n = self.buckets.len();
            while self.active_bucket < n && self.buckets[self.active_bucket].is_empty() {
                self.active_bucket += 1;
            }
            if self.active_bucket < n {
                self.current.extend(self.buckets[self.active_bucket].drain(..));
                sort(&mut self.current);
                self.active_bucket += 1;
                continue;
            }

            if self.overflow.is_empty() {
                return None;
            }
            self.rebucketize();
        }
    }

    fn remove(&mut self, id: EventId) -> Option<T> {
        let item = remove_sorted(&mut self.current, id)
            .or_else(|| {
                self.buckets[self.active_bucket..]
                    .iter_mut()
                    .find_map(|bucket| remove_unsorted(bucket, id))
            })
            .or_else(|| remove_unsorted(&mut self.overflow, id))?;
        self.count -= 1;
        Some(item)
    }
}
