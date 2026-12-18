use std::collections::VecDeque;

use super::{
    Entry, EventId, IdSequence, PendingEventSet, bucket_of, insert_sorted, remove_sorted,
    remove_unsorted, seconds, sort, time_range,
};
use crate::time::SimTime;

const DEFAULT_BUCKETS_PER_TIER: usize = 64;
const MAX_TIERS: usize = 8;
/// Entries collected in the sorted current list before the first tier is laid out.
const BOOTSTRAP_THRESHOLD: usize = 32;
/// A bucket larger than this is split into a finer tier instead of being sorted whole.
const SUBDIVIDE_THRESHOLD: usize = 50;
/// Bucket width = α × average gap between events, so a bucket holds about α events.
const WIDTH_ALPHA: f64 = 2.0;

/// `N` unsorted buckets of equal width covering `[base, end)`.
#[derive(Debug)]
struct Tier<T> {
    buckets: Vec<Vec<Entry<T>>>,
    width: f64,
    base: f64,
    /// Kept rather than computed, so a finer tier ends exactly where its coarser tier resumes and
    /// rounding can leave no gap or overlap between them.
    end: f64,
    /// First bucket not yet handed out.
    active: usize,
}

impl<T> Tier<T> {
    fn new(bucket_count: usize, width: f64, base: f64, end: f64) -> Self {
        Self {
            buckets: (0..bucket_count).map(|_| Vec::new()).collect(),
            width,
            base,
            end,
            active: 0,
        }
    }

    /// Splits the range `[start, end)` of one coarser bucket of width `coarse_width` into a tier of
    /// its own and spreads the bucket's entries over it.
    fn subdivide(entries: Vec<Entry<T>>, start: f64, end: f64, coarse_width: f64, n: usize) -> Self {
        let width = (coarse_width / n as f64).max(f64::MIN_POSITIVE);
        let mut tier = Self::new(n, width, start, end);
        for entry in entries {
            let t = seconds(&entry);
            tier.insert(t, entry);
        }
        tier
    }

    /// Where the buckets not yet handed out begin.
    fn active_start(&self) -> f64 {
        if self.active == self.buckets.len() {
            self.end
        } else {
            self.base + self.active as f64 * self.width
        }
    }

    /// Whether `t` falls in the part of the tier not yet handed out.
    fn holds(&self, t: f64) -> bool {
        t >= self.active_start() && t < self.end
    }

    /// Adds an entry the tier [`holds`](Self::holds).
    fn insert(&mut self, t: f64, entry: Entry<T>) {
        let last = self.buckets.len() - 1;
        let index = bucket_of(t, self.base, self.width).clamp(self.active, last);
        self.buckets[index].push(entry);
    }
}

/// Multi-tier MList, after Goh & Thng and the Ladder Queue (SharpSim `MultiTierMListEventList`).
///
/// Tiers form a hierarchy from coarsest (first) to finest (last). A bucket that is too large when
/// its turn comes is split on demand into a finer tier, up to [`MAX_TIERS`] deep. Pops drain the
/// finest tier first; inserts go to the finest tier that covers the entry's time.
///
/// Suits large queues with wide or multimodal time scales.
#[derive(Debug)]
pub struct MultiTierMListEventList<T> {
    buckets_per_tier: usize,
    current: VecDeque<Entry<T>>,
    overflow: Vec<Entry<T>>,
    tiers: Vec<Tier<T>>,
    count: usize,
    bootstrapped: bool,
    ids: IdSequence,
}

impl<T> MultiTierMListEventList<T> {
    pub fn new() -> Self {
        Self::with_buckets_per_tier(DEFAULT_BUCKETS_PER_TIER)
    }

    /// # Panics
    /// If `buckets_per_tier` is zero.
    pub fn with_buckets_per_tier(buckets_per_tier: usize) -> Self {
        assert!(
            buckets_per_tier > 0,
            "MultiTierMListEventList needs at least one bucket per tier"
        );
        Self {
            buckets_per_tier,
            current: VecDeque::new(),
            overflow: Vec::new(),
            tiers: Vec::new(),
            count: 0,
            bootstrapped: false,
            ids: IdSequence::default(),
        }
    }

    /// Inserts into the finest tier that covers the entry's time. An entry no tier covers is
    /// either earlier than everything left in the tiers (current list) or later (overflow).
    fn place(&mut self, entry: Entry<T>) {
        let t = seconds(&entry);
        if let Some(tier) = self.tiers.iter_mut().rev().find(|tier| tier.holds(t)) {
            tier.insert(t, entry);
            return;
        }

        let is_past = self
            .tiers
            .last()
            .is_some_and(|finest| t < finest.active_start());
        if is_past {
            insert_sorted(&mut self.current, entry);
        } else {
            self.overflow.push(entry);
        }
    }

    /// Takes the next non-empty bucket, splitting it into a finer tier first when it is large.
    fn dequeue_next_bucket(&mut self) -> Option<Vec<Entry<T>>> {
        let n = self.buckets_per_tier;
        loop {
            let depth = self.tiers.len();
            let Some(tier) = self.tiers.last_mut() else {
                if self.overflow.is_empty() {
                    return None;
                }
                self.build_tier_from_overflow();
                continue;
            };

            while tier.active < n && tier.buckets[tier.active].is_empty() {
                tier.active += 1;
            }
            if tier.active == n {
                // The finest tier is used up: go back to the next coarser one.
                self.tiers.pop();
                continue;
            }

            let start = tier.active_start();
            let bucket = std::mem::take(&mut tier.buckets[tier.active]);
            tier.active += 1;

            if bucket.len() > SUBDIVIDE_THRESHOLD && depth < MAX_TIERS {
                let finer = Tier::subdivide(bucket, start, tier.active_start(), tier.width, n);
                self.tiers.push(finer);
                continue;
            }
            return Some(bucket);
        }
    }

    /// After every tier is used up, lays the overflow out as a new tier. Entries past its end stay
    /// in the overflow.
    fn build_tier_from_overflow(&mut self) {
        let n = self.buckets_per_tier;
        let (t_min, t_max) = time_range(&self.overflow);
        let span = t_max - t_min;
        let width = if self.overflow.len() > 1 && span > 0.0 {
            WIDTH_ALPHA * span / (self.overflow.len() - 1) as f64
        } else {
            1.0
        };

        let tier = Tier::new(n, width, t_min, t_min + n as f64 * width);
        let entries = std::mem::take(&mut self.overflow);
        self.fill_tier(tier, entries);
    }

    /// Lays the first tier out from the sorted current list, keeping the earliest entries there.
    fn bootstrap(&mut self) {
        let remaining = self.current.len();
        if remaining < 2 {
            return;
        }
        let span = seconds(&self.current[remaining - 1]) - seconds(&self.current[0]);
        if span <= 0.0 {
            return;
        }

        let n = self.buckets_per_tier;
        let width = WIDTH_ALPHA * span / (remaining - 1) as f64;
        let keep = (n / 4).min(remaining / 2).max(1);
        let base = seconds(&self.current[keep - 1]);

        let tier = Tier::new(n, width, base, base + n as f64 * width);
        let rest = self.current.split_off(keep);
        self.fill_tier(tier, rest);
        self.bootstrapped = true;
    }

    /// Adds `tier` as the finest tier holding `entries`; entries past its end go to the overflow.
    fn fill_tier(&mut self, mut tier: Tier<T>, entries: impl IntoIterator<Item = Entry<T>>) {
        for entry in entries {
            let t = seconds(&entry);
            if tier.holds(t) {
                tier.insert(t, entry);
            } else {
                self.overflow.push(entry);
            }
        }
        self.tiers.push(tier);
    }
}

impl<T> Default for MultiTierMListEventList<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> PendingEventSet<T> for MultiTierMListEventList<T> {
    fn count(&self) -> usize {
        self.count
    }

    fn add(&mut self, time: SimTime, item: T) -> EventId {
        let id = self.ids.next(time);
        let entry = (id, item);
        self.count += 1;

        if self.bootstrapped {
            self.place(entry);
        } else {
            insert_sorted(&mut self.current, entry);
            if self.current.len() >= BOOTSTRAP_THRESHOLD {
                self.bootstrap();
            }
        }
        id
    }

    fn retrieve_next(&mut self) -> Option<(EventId, T)> {
        if self.count == 0 {
            return None;
        }
        if self.current.is_empty() {
            let bucket = self.dequeue_next_bucket()?;
            self.current.extend(bucket);
            sort(&mut self.current);
        }
        let entry = self.current.pop_front()?;
        self.count -= 1;
        Some(entry)
    }

    fn remove(&mut self, id: EventId) -> Option<T> {
        let item = remove_sorted(&mut self.current, id)
            .or_else(|| {
                self.tiers.iter_mut().find_map(|tier| {
                    tier.buckets[tier.active..]
                        .iter_mut()
                        .find_map(|bucket| remove_unsorted(bucket, id))
                })
            })
            .or_else(|| remove_unsorted(&mut self.overflow, id))?;
        self.count -= 1;
        Some(item)
    }
}
