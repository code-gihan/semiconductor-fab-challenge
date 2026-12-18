use std::cell::RefCell;
use std::rc::Rc;

use des_engine::{
    Event, EventList, History, MListEventList, NodeRef, SimNode, SimNodeBase, SimObject, SimTime,
    Simulation,
};

/// Records what happened, in order.
#[derive(Default)]
struct Log {
    lines: Vec<String>,
}

impl History for Log {
    fn initialize_report(&mut self, now: SimTime) {
        self.lines.push(format!("report starts at {now}"));
    }

    fn report_weekly(&mut self, now: SimTime) {
        self.lines.push(format!("weekly report at {now}"));
    }
}

fn simulation() -> Simulation<Log> {
    Simulation::new(EventList::new(), Log::default())
}

fn note(sim: &mut Simulation<Log>, text: &str) {
    let line = format!("{text} at {}", sim.now());
    sim.history_mut().lines.push(line);
}

#[test]
fn delayed_actions_run_in_time_order() {
    let mut sim = simulation();
    sim.delay(10, vec![Box::new(|sim| note(sim, "world"))]);
    sim.delay(5, vec![Box::new(|sim| note(sim, "hello"))]);
    sim.delay_until(7.5, vec![Box::new(|sim| note(sim, "between"))]);
    sim.run(100);

    assert_eq!(
        sim.history().lines,
        ["report starts at 0", "hello at 5", "between at 7.5", "world at 10"]
    );
    assert_eq!(sim.now(), SimTime::from_seconds(10));
}

#[test]
fn actions_of_one_delay_run_in_list_order_and_same_times_first_in_first_out() {
    let mut sim = simulation();
    sim.delay(1, vec![Box::new(|sim| note(sim, "a")), Box::new(|sim| note(sim, "b"))]);
    sim.delay(1, vec![Box::new(|sim| note(sim, "c"))]);
    sim.run(10);

    assert_eq!(sim.history().lines[1..], ["a at 1", "b at 1", "c at 1"]);
}

#[test]
fn run_stops_before_events_past_the_end() {
    let mut sim = simulation();
    sim.delay(5, vec![Box::new(|sim| note(sim, "inside"))]);
    sim.delay(20, vec![Box::new(|sim| note(sim, "outside"))]);
    sim.run(10);

    assert_eq!(sim.history().lines, ["report starts at 0", "inside at 5"]);
    assert_eq!(sim.now(), SimTime::from_seconds(5));
}

#[test]
fn cancelled_events_do_not_run() {
    let mut sim = simulation();
    let id = sim.delay(5, vec![Box::new(|sim| note(sim, "cancelled"))]);
    assert!(sim.cancel(id));
    assert!(!sim.cancel(id));
    sim.run(10);

    assert_eq!(sim.history().lines, ["report starts at 0"]);
}

#[test]
fn reports_follow_the_warm_up() {
    let mut sim = Simulation::new(MListEventList::new(), Log::default());
    sim.run_with_warm_up(SimTime::from_days(21), SimTime::from_days(1));

    let day = SimTime::from_days(1);
    assert_eq!(
        sim.history().lines,
        [
            format!("report starts at {day}"),
            format!("weekly report at {}", day + SimTime::WEEK),
            format!("weekly report at {}", day + SimTime::WEEK + SimTime::WEEK),
        ]
    );
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Light {
    On,
    Off,
}

/// Toggles itself every second through events that hold its handle.
struct Lamp {
    base: SimNodeBase<Light, u32>,
    toggles: u32,
}

impl SimObject for Lamp {
    fn id(&self) -> i32 {
        self.base.id()
    }

    fn name(&self) -> &str {
        self.base.name()
    }
}

impl SimNode<Log> for Lamp {
    fn initialize(this: &NodeRef<Self>, sim: &mut Simulation<Log>) {
        let mut lamp = this.borrow_mut();
        lamp.base.initialize();
        lamp.toggles = 0;
        lamp.base.set_state(sim.now(), Light::Off);
        sim.schedule(Toggle {
            time: sim.now() + SimTime::from_seconds(1),
            lamp: Rc::clone(this),
        });
    }
}

struct Toggle {
    time: SimTime,
    lamp: NodeRef<Lamp>,
}

impl Event<Log> for Toggle {
    fn time(&self) -> SimTime {
        self.time
    }

    fn execute(self: Box<Self>, sim: &mut Simulation<Log>) {
        {
            let mut lamp = self.lamp.borrow_mut();
            let next = match lamp.base.state() {
                Some(Light::Off) => Light::On,
                _ => Light::Off,
            };
            lamp.base.set_state(sim.now(), next);
            let toggle_number = lamp.toggles;
            lamp.base.entities.push(toggle_number);
            lamp.toggles += 1;
        }
        let time = self.time + SimTime::from_seconds(1);
        sim.schedule(Toggle { time, ..*self });
    }
}

#[test]
fn nodes_are_initialized_on_every_run_and_drive_their_own_events() {
    let mut sim = simulation();
    let lamp = sim.add_node(Lamp {
        base: SimNodeBase::new(1, "Lamp1"),
        toggles: 99,
    });
    assert_eq!(lamp.borrow().describe(), "[Lamp] Id: 1, Name: Lamp1");
    assert_eq!(sim.nodes().count(), 1);

    sim.run(3.5);
    {
        let lamp = lamp.borrow();
        assert_eq!(lamp.toggles, 3);
        assert_eq!(lamp.base.state(), Some(&Light::On));
        assert_eq!(lamp.base.last_state_updated_time(), SimTime::from_seconds(3));
        assert_eq!(lamp.base.entities, [0, 1, 2]);
    }

    // A second run initializes the node again; its toggle events continue from where they were.
    sim.run(5.5);
    assert_eq!(lamp.borrow().toggles, 2);
    assert_eq!(lamp.borrow().base.entities, [0, 1]);
}

#[test]
fn shared_state_can_be_reached_from_actions() {
    let counter = Rc::new(RefCell::new(0));
    let mut sim = simulation();
    for delay in 1..=3 {
        let counter = Rc::clone(&counter);
        sim.delay(delay, vec![Box::new(move |_| *counter.borrow_mut() += 1)]);
    }
    sim.run(10);
    assert_eq!(*counter.borrow(), 3);
}
