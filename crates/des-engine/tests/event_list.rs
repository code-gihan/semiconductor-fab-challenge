//! Port of SharpSim's `EventListTests`, run against every pending event set, plus checks that all
//! three hand back the same sequence.

use des_engine::{
    EventId, EventList, MListEventList, MultiTierMListEventList, PendingEventSet, Random, SimTime,
};

type Factory = fn() -> Box<dyn PendingEventSet<u32>>;

const IMPLEMENTATIONS: [(&str, Factory); 3] = [
    ("EventList", || Box::new(EventList::new())),
    ("MListEventList", || Box::new(MListEventList::new())),
    ("MultiTierMListEventList", || {
        Box::new(MultiTierMListEventList::new())
    }),
];

/// Whole seconds in `[low, high)`.
fn random_seconds(random: &mut Random, low: i64, high: i64) -> SimTime {
    SimTime::from_seconds(low + (random.next_double() * (high - low) as f64) as i64)
}

fn pop_all(list: &mut dyn PendingEventSet<u32>) -> Vec<(EventId, u32)> {
    std::iter::from_fn(|| list.retrieve_next()).collect()
}

fn pop_times(list: &mut dyn PendingEventSet<u32>) -> Vec<SimTime> {
    pop_all(list).into_iter().map(|(id, _)| id.time()).collect()
}

/// Adds `times` in order, then checks they come back sorted and the list ends empty.
fn assert_pops_sorted(name: &str, list: &mut dyn PendingEventSet<u32>, times: &[SimTime]) {
    for (item, &time) in (0..).zip(times) {
        list.add(time, item);
    }
    assert_eq!(list.count(), times.len(), "{name}");

    let mut expected = times.to_vec();
    expected.sort();
    assert_eq!(pop_times(list), expected, "{name}");
    assert_eq!(list.count(), 0, "{name}");
    assert!(list.retrieve_next().is_none(), "{name}");
}

#[test]
fn random_insertion_pops_in_time_order() {
    for (name, factory) in IMPLEMENTATIONS {
        let mut random = Random::new(42);
        let times: Vec<_> = (0..100)
            .map(|_| random_seconds(&mut random, 0, 100_000))
            .collect();
        assert_pops_sorted(name, factory().as_mut(), &times);
    }
}

#[test]
fn sequential_insertion_pops_in_order() {
    for (name, factory) in IMPLEMENTATIONS {
        let times: Vec<_> = (0..100).map(SimTime::from_seconds).collect();
        assert_pops_sorted(name, factory().as_mut(), &times);
    }
}

#[test]
fn reverse_insertion_pops_in_order() {
    for (name, factory) in IMPLEMENTATIONS {
        let times: Vec<_> = (0..100).rev().map(SimTime::from_seconds).collect();
        assert_pops_sorted(name, factory().as_mut(), &times);
    }
}

#[test]
fn clustered_times_pop_in_order() {
    // Two clusters far apart: hard for the bucket width estimate.
    for (name, factory) in IMPLEMENTATIONS {
        let mut random = Random::new(123);
        let mut times: Vec<_> = (0..50)
            .map(|_| random_seconds(&mut random, 0, 1_000))
            .collect();
        times.extend((0..50).map(|_| random_seconds(&mut random, 900_000, 1_000_000)));
        assert_pops_sorted(name, factory().as_mut(), &times);
    }
}

#[test]
fn interleaved_add_pop_maintains_order() {
    // DES semantics: an event is always scheduled at now + delay.
    for (name, factory) in IMPLEMENTATIONS {
        let mut list = factory();
        let mut random = Random::new(7);
        let mut now = SimTime::ZERO;
        let mut added = 0;
        let mut popped = 0;

        while added < 20 {
            list.add(now + random_seconds(&mut random, 1, 1_000), added);
            added += 1;
        }
        while popped < 100 {
            if added < 100 && (list.count() == 0 || random.next_double() < 0.5) {
                list.add(now + random_seconds(&mut random, 1, 1_000), added);
                added += 1;
            } else {
                let (id, _) = list.retrieve_next().expect(name);
                assert!(id.time() >= now, "{name}: order violated {} < {now}", id.time());
                now = id.time();
                popped += 1;
            }
        }
        assert_eq!(list.count(), 0, "{name}");
    }
}

#[test]
fn remove_decreases_count_and_excludes_event() {
    for (name, factory) in IMPLEMENTATIONS {
        let mut list = factory();
        let ids: Vec<_> = (0..100)
            .map(|i| list.add(SimTime::from_seconds(i64::from(i) * 10), i))
            .collect();
        assert_eq!(list.count(), 100, "{name}");

        for (item, &id) in (0..).zip(&ids).skip(1).step_by(2) {
            assert_eq!(list.remove(id), Some(item), "{name}");
        }
        assert_eq!(list.count(), 50, "{name}");
        assert_eq!(list.remove(ids[1]), None, "{name}: removed twice");

        let items: Vec<_> = pop_all(list.as_mut()).into_iter().map(|(_, item)| item).collect();
        assert_eq!(items, (0..100).step_by(2).collect::<Vec<_>>(), "{name}");
    }
}

#[test]
fn equal_times_pop_first_in_first_out() {
    for (name, factory) in IMPLEMENTATIONS {
        let mut list = factory();
        // 200 items over 5 distinct times, added round-robin.
        for item in 0..200 {
            list.add(SimTime::from_seconds(i64::from(item % 5)), item);
        }
        let items: Vec<_> = pop_all(list.as_mut()).into_iter().map(|(_, item)| item).collect();
        let expected: Vec<_> = (0..5)
            .flat_map(|time| (time..200).step_by(5))
            .collect();
        assert_eq!(items, expected, "{name}");
    }
}

/// A hold-model run with many simultaneous events (delays rounded to whole seconds), occasional
/// cancellations and far-future outliers that the clock later reaches, so the buckets overflow, get
/// laid out again and get subdivided.
fn hold_model_trace(list: &mut dyn PendingEventSet<u32>) -> Vec<(EventId, u32)> {
    let mut random = Random::new(2024);
    let mut now = SimTime::ZERO;
    let mut next_item = 0;
    let mut waiting = Vec::new();
    let mut trace = Vec::new();

    let mut schedule = |list: &mut dyn PendingEventSet<u32>, now: SimTime, random: &mut Random| {
        let delay = if random.next_double() < 0.02 {
            random_seconds(random, 100, 2_000)
        } else {
            SimTime::from_seconds((-3.0 * random.next_double().ln()).round() as i64)
        };
        let id = list.add(now + delay, next_item);
        next_item += 1;
        id
    };

    // About 300 events in flight with a mean delay near 3 s: 100 000 steps cover some 1 000 s.
    for _ in 0..300 {
        waiting.push(schedule(list, now, &mut random));
    }
    for step in 0..100_000 {
        if step % 97 == 0 {
            let index = (random.next_double() * waiting.len() as f64) as usize;
            list.remove(waiting.swap_remove(index));
        }
        let (id, item) = list.retrieve_next().expect("list ran dry");
        now = id.time();
        trace.push((id, item));
        waiting.push(schedule(list, now, &mut random));
    }
    trace
}

#[test]
fn all_implementations_pop_the_same_sequence() {
    let traces: Vec<_> = IMPLEMENTATIONS
        .iter()
        .map(|(_, factory)| hold_model_trace(factory().as_mut()))
        .collect();

    let reference = &traces[0];
    assert!(
        reference.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "EventList popped out of (time, insertion) order"
    );
    for ((name, _), trace) in IMPLEMENTATIONS.iter().zip(&traces).skip(1) {
        assert!(trace == reference, "{name} differs from EventList");
    }
}
