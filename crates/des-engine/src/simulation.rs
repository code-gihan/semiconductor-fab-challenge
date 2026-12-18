//! The simulation clock and run loop (SharpSim `Simulation<THistory>`).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;

use crate::event::{Action, Event, TimeDelayEvent};
use crate::event_list::{EventId, PendingEventSet};
use crate::node::{NodeRef, SimNode};
use crate::time::SimTime;

/// Collects the run's statistics (SharpSim `IHistory`).
pub trait History {
    /// Called when the warm-up period ends: statistics gathered from here on count.
    fn initialize_report(&mut self, now: SimTime);

    /// Called every simulated week after the warm-up.
    fn report_weekly(&mut self, now: SimTime);
}

/// Calls [`SimNode::initialize`] for one registered node.
type Initializer<H> = Rc<dyn Fn(&mut Simulation<H>)>;

struct RegisteredNode<H> {
    node: Rc<RefCell<dyn SimNode<H>>>,
    initialize: Initializer<H>,
}

/// Owns the pending event set and the clock, and drives the run loop.
pub struct Simulation<H> {
    event_list: Box<dyn PendingEventSet<Box<dyn Event<H>>>>,
    now: SimTime,
    nodes: Vec<RegisteredNode<H>>,
    last_run_elapsed: Duration,
    history: H,
}

impl<H: History + 'static> Simulation<H> {
    /// `event_list` is any [`PendingEventSet`]: `EventList::new()`, `MListEventList::new()`, ...
    pub fn new(
        event_list: impl PendingEventSet<Box<dyn Event<H>>> + 'static,
        history: H,
    ) -> Self {
        Self {
            event_list: Box::new(event_list),
            now: SimTime::ZERO,
            nodes: Vec::new(),
            last_run_elapsed: Duration::ZERO,
            history,
        }
    }

    pub fn now(&self) -> SimTime {
        self.now
    }

    pub fn history(&self) -> &H {
        &self.history
    }

    pub fn history_mut(&mut self) -> &mut H {
        &mut self.history
    }

    /// Wall-clock time the last [`run`](Self::run) took.
    pub fn last_run_elapsed(&self) -> Duration {
        self.last_run_elapsed
    }

    /// Registered nodes, in the order they were added.
    pub fn nodes(&self) -> impl Iterator<Item = &Rc<RefCell<dyn SimNode<H>>>> {
        self.nodes.iter().map(|registered| &registered.node)
    }

    /// Registers a node, to be initialized at the start of every run, and returns its handle.
    pub fn add_node<N: SimNode<H> + 'static>(&mut self, node: N) -> NodeRef<N> {
        let node = Rc::new(RefCell::new(node));
        let handle = Rc::clone(&node);
        self.nodes.push(RegisteredNode {
            node: Rc::clone(&node) as Rc<RefCell<dyn SimNode<H>>>,
            initialize: Rc::new(move |sim| N::initialize(&handle, sim)),
        });
        node
    }

    pub fn schedule(&mut self, event: impl Event<H> + 'static) -> EventId {
        self.event_list.add(event.time(), Box::new(event))
    }

    /// Takes back a scheduled event that has not fired yet. Returns whether it was still waiting.
    pub fn cancel(&mut self, id: EventId) -> bool {
        self.event_list.remove(id).is_some()
    }

    /// Runs `actions` in order once `delay` has passed.
    pub fn delay(&mut self, delay: impl Into<SimTime>, actions: Vec<Action<H>>) -> EventId {
        let time = self.now + delay.into();
        self.schedule(TimeDelayEvent::new(time, actions))
    }

    /// Runs `actions` in order at `time`.
    pub fn delay_until(&mut self, time: impl Into<SimTime>, actions: Vec<Action<H>>) -> EventId {
        self.schedule(TimeDelayEvent::new(time, actions))
    }

    /// [`run_with_warm_up`](Self::run_with_warm_up) without a warm-up period.
    pub fn run(&mut self, end_of_simulation: impl Into<SimTime>) {
        self.run_with_warm_up(end_of_simulation, SimTime::ZERO);
    }

    /// Initializes every node, then executes events in time order until none is left or the next
    /// one is due after `end_of_simulation`. [`History::initialize_report`] is called once
    /// `warm_up_period` has passed, then [`History::report_weekly`] every simulated week.
    pub fn run_with_warm_up(
        &mut self,
        end_of_simulation: impl Into<SimTime>,
        warm_up_period: impl Into<SimTime>,
    ) {
        let end_of_simulation = end_of_simulation.into();
        let initializers: Vec<_> = self
            .nodes
            .iter()
            .map(|registered| Rc::clone(&registered.initialize))
            .collect();
        for initialize in initializers {
            initialize(self);
        }

        let started = Instant::now();
        self.delay(warm_up_period, vec![Box::new(Self::on_warm_up_end)]);
        while let Some((id, event)) = self.event_list.retrieve_next() {
            if id.time() > end_of_simulation {
                break;
            }
            self.now = id.time();
            event.execute(self);
        }

        self.last_run_elapsed = started.elapsed();
        log::info!(
            "Simulation finished in {:.3} s ({:?})",
            self.last_run_elapsed.as_secs_f64(),
            self.last_run_elapsed
        );
    }

    fn on_warm_up_end(&mut self) {
        self.history.initialize_report(self.now);
        self.delay(SimTime::WEEK, vec![Box::new(Self::weekly_report)]);
    }

    fn weekly_report(&mut self) {
        self.history.report_weekly(self.now);
        self.delay(SimTime::WEEK, vec![Box::new(Self::weekly_report)]);
    }
}
