//! JavaScript bindings of the simulation engine and the SMT2020 fab. Built for
//! `wasm32-unknown-unknown`, then turned into an ES module by `wasm-bindgen --target web` (see
//! `web/package.json`).

mod fab;

use std::rc::Rc;

use des_engine::{
    Distribution, Event, EventList, History, MListEventList, MultiTierMListEventList, NodeRef,
    Random, SimNode, SimNodeBase, SimObject, SimTime, Simulation,
};
use wasm_bindgen::prelude::*;

/// Version of the simulation engine.
#[wasm_bindgen(js_name = engineVersion)]
pub fn engine_version() -> String {
    des_engine::VERSION.to_string()
}

/// Pending event set to run the engine with.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug)]
pub enum EventListKind {
    EventList,
    MListEventList,
    MultiTierMListEventList,
}

/// Outcome of one engine run.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug)]
pub struct RunSummary {
    #[wasm_bindgen(js_name = executedEvents)]
    pub executed_events: f64,
    /// Simulated seconds at the last executed event.
    #[wasm_bindgen(js_name = endTime)]
    pub end_time: f64,
    /// Wall-clock milliseconds the run took.
    #[wasm_bindgen(js_name = elapsedMs)]
    pub elapsed_ms: f64,
}

/// Engine smoke test, the hold model: `hold` events stay in flight, and each one that fires
/// schedules the next after an exponential delay of mean 1 s, until `end_seconds` of simulated time.
#[wasm_bindgen(js_name = runHoldModel)]
pub fn run_hold_model(kind: EventListKind, hold: u32, end_seconds: f64, seed: u32) -> RunSummary {
    let history = HoldHistory::default();
    let mut sim = match kind {
        EventListKind::EventList => Simulation::new(EventList::new(), history),
        EventListKind::MListEventList => Simulation::new(MListEventList::new(), history),
        EventListKind::MultiTierMListEventList => {
            Simulation::new(MultiTierMListEventList::new(), history)
        }
    };
    sim.add_node(Generator {
        base: SimNodeBase::new(1, "Generator"),
        random: Random::new(u64::from(seed)),
        delay: Distribution::exponential(1.0).expect("a positive mean is valid"),
        hold,
    });

    sim.run(end_seconds);

    RunSummary {
        executed_events: sim.history().executed_events as f64,
        end_time: sim.now().to_second(),
        elapsed_ms: sim.last_run_elapsed().as_secs_f64() * 1_000.0,
    }
}

#[derive(Default)]
struct HoldHistory {
    executed_events: u64,
}

impl History for HoldHistory {
    fn initialize_report(&mut self, _now: SimTime) {}

    fn report_weekly(&mut self, _now: SimTime) {}
}

/// Keeps `hold` [`Hold`] events in flight.
struct Generator {
    base: SimNodeBase<(), ()>,
    random: Random,
    delay: Distribution,
    hold: u32,
}

impl Generator {
    fn next_delay(&mut self) -> SimTime {
        SimTime::from_seconds_f64(self.delay.get_number(&mut self.random))
    }
}

impl SimObject for Generator {
    fn id(&self) -> i32 {
        self.base.id()
    }

    fn name(&self) -> &str {
        self.base.name()
    }
}

impl SimNode<HoldHistory> for Generator {
    fn initialize(this: &NodeRef<Self>, sim: &mut Simulation<HoldHistory>) {
        let mut generator = this.borrow_mut();
        generator.base.initialize();
        for _ in 0..generator.hold {
            let time = sim.now() + generator.next_delay();
            sim.schedule(Hold {
                time,
                generator: Rc::clone(this),
            });
        }
    }
}

struct Hold {
    time: SimTime,
    generator: NodeRef<Generator>,
}

impl Event<HoldHistory> for Hold {
    fn time(&self) -> SimTime {
        self.time
    }

    fn execute(self: Box<Self>, sim: &mut Simulation<HoldHistory>) {
        sim.history_mut().executed_events += 1;
        let time = self.time + self.generator.borrow_mut().next_delay();
        sim.schedule(Hold { time, ..*self });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_event_list_runs_the_same_model() {
        let summaries = [
            EventListKind::EventList,
            EventListKind::MListEventList,
            EventListKind::MultiTierMListEventList,
        ]
        .map(|kind| run_hold_model(kind, 100, 50.0, 7));

        // About hold × end / mean delay = 100 × 50 / 1 events.
        assert!((4_000.0..6_000.0).contains(&summaries[0].executed_events));
        for summary in &summaries[1..] {
            assert_eq!(summary.executed_events, summaries[0].executed_events);
            assert_eq!(summary.end_time, summaries[0].end_time);
        }
    }
}
