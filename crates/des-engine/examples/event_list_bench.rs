//! Port of SharpSim's `EventListBenchmark`: compares the pending event sets.
//!
//! `cargo run -p des-engine --release --example event_list_bench`

use std::time::Instant;

use des_engine::{
    EventList, MListEventList, MultiTierMListEventList, PendingEventSet, Random, SimTime,
};

type Factory = fn() -> Box<dyn PendingEventSet<()>>;

const IMPLEMENTATIONS: [(&str, Factory); 3] = [
    ("EventList              ", || Box::new(EventList::new())),
    ("MListEventList         ", || Box::new(MListEventList::new())),
    ("MultiTierMListEventList", || {
        Box::new(MultiTierMListEventList::new())
    }),
];

/// Milliseconds `run` takes, after one warm-up call.
fn time_ms(mut run: impl FnMut()) -> f64 {
    run();
    let started = Instant::now();
    run();
    started.elapsed().as_secs_f64() * 1_000.0
}

/// Adds every time, then pops everything.
fn fill_then_drain(list: &mut dyn PendingEventSet<()>, times: &[SimTime]) {
    for &time in times {
        list.add(time, ());
    }
    while list.retrieve_next().is_some() {}
}

/// Keeps `hold` events in flight: each step pops one and schedules one at now + Exp(1 s).
fn hold_model(list: &mut dyn PendingEventSet<()>, steps: usize, hold: usize) {
    let mut random = Random::new(7);
    let mut exponential_delay = || SimTime::from_seconds_f64(-random.next_double().ln());
    for _ in 0..hold {
        list.add(exponential_delay(), ());
    }
    for _ in 0..steps {
        let Some((id, ())) = list.retrieve_next() else {
            break;
        };
        list.add(id.time() + exponential_delay(), ());
    }
}

fn main() {
    println!("[Fill-then-Drain] add N events, then pop them all");
    println!("      size | impl                    | total(ms) |    ops/sec");
    println!("-----------|-------------------------|-----------|-----------");
    for size in [1_000, 10_000, 100_000] {
        let mut random = Random::new(42);
        let times: Vec<_> = (0..size)
            .map(|_| SimTime::from_seconds_f64(random.next_double() * size as f64))
            .collect();
        for (name, factory) in IMPLEMENTATIONS {
            let ms = time_ms(|| fill_then_drain(factory().as_mut(), &times));
            let ops = (size * 2) as f64 / (ms / 1_000.0);
            println!("{size:>10} | {name} | {ms:>9.2} | {ops:>10.0}");
        }
    }

    println!();
    println!("[DES Hold-Model] keep `hold` events in flight for `steps` pop-then-schedule cycles");
    println!("     steps |   hold | impl                    | total(ms) |   step/sec");
    println!("-----------|--------|-------------------------|-----------|-----------");
    for steps in [10_000, 100_000, 1_000_000] {
        for hold in [100, 1_000, 10_000] {
            for (name, factory) in IMPLEMENTATIONS {
                let ms = time_ms(|| hold_model(factory().as_mut(), steps, hold));
                let rate = steps as f64 / (ms / 1_000.0);
                println!("{steps:>10} | {hold:>6} | {name} | {ms:>9.2} | {rate:>10.0}");
            }
        }
    }
}
