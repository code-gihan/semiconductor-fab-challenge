use std::cell::{Ref, RefCell};
use std::rc::Rc;
use std::time::Duration;

use des_engine::{Event, History, NodeRef, PendingEventSet, SimTime, Simulation};

use crate::coupled::Coupled;
use crate::network::Network;

/// Watches a simulation at the engine's report times, with a read-only view of the models.
pub trait Observer<M>: 'static {
    /// The warm-up ended: statistics count from here on. Without a warm-up this is not called and
    /// statistics count from the start.
    fn warm_up_ended(&mut self, now: SimTime, network: &Network<M>);

    /// A simulated week passed, counted from the end of the warm-up.
    fn week_passed(&mut self, now: SimTime, network: &Network<M>);
}

/// The engine [`History`] of a DEVS simulation: hands the engine's report times to an
/// [`Observer`].
pub struct Observed<M, O> {
    network: NodeRef<Network<M>>,
    observer: O,
}

impl<M: Clone + 'static, O: Observer<M>> History for Observed<M, O> {
    fn initialize_report(&mut self, now: SimTime) {
        // Without a warm-up the engine still reports its end, at time zero but after the models'
        // first events there. Statistics then count from before those events: nothing to report.
        if now > SimTime::ZERO {
            self.observer.warm_up_ended(now, &self.network.borrow());
        }
    }

    fn report_weekly(&mut self, now: SimTime) {
        self.observer.week_passed(now, &self.network.borrow());
    }
}

/// Root of a DEVS simulation on the engine: the flattened model, the engine's [`Simulation`] that
/// holds one event per scheduled model, and an [`Observer`].
pub struct Simulator<M, O> {
    simulation: Simulation<Observed<M, O>>,
    network: NodeRef<Network<M>>,
}

impl<M: Clone + 'static, O: Observer<M>> Simulator<M, O> {
    /// Builds the simulator for `root`, with every model in its initial state at time zero.
    /// `event_list` is any engine pending event set: `MListEventList::new()`, ...
    pub fn new(
        root: Coupled<M>,
        event_list: impl PendingEventSet<Box<dyn Event<Observed<M, O>>>> + 'static,
        observer: O,
    ) -> Self {
        let network = Rc::new(RefCell::new(Network::new(root)));
        let history = Observed {
            network: Rc::clone(&network),
            observer,
        };
        let mut simulation = Simulation::new(event_list, history);
        Network::start(&network, &mut simulation);
        Self {
            simulation,
            network,
        }
    }

    /// Runs the model from time zero to `end`, with statistics counting after `warm_up`.
    ///
    /// A simulator runs once: the engine's run loop ends by taking the first event past `end` out
    /// of the pending event set, so the run cannot be resumed.
    pub fn run(mut self, end: SimTime, warm_up: SimTime) -> Finished<M, O> {
        assert!(
            SimTime::ZERO <= warm_up && warm_up <= end,
            "the warm-up must lie within the run"
        );
        self.simulation.run_with_warm_up(end, warm_up);
        Finished {
            simulator: self,
            end,
        }
    }
}

/// A simulator that ran: the models stay in their state at the end of the run.
pub struct Finished<M, O> {
    simulator: Simulator<M, O>,
    end: SimTime,
}

impl<M: Clone + 'static, O: Observer<M>> Finished<M, O> {
    /// The end of the run. No model changed state after its last event, so their states hold
    /// until this time.
    pub fn end(&self) -> SimTime {
        self.end
    }

    pub fn network(&self) -> Ref<'_, Network<M>> {
        self.simulator.network.borrow()
    }

    pub fn observer(&self) -> &O {
        &self.simulator.simulation.history().observer
    }

    /// Wall-clock time the run took.
    pub fn elapsed(&self) -> Duration {
        self.simulator.simulation.last_run_elapsed()
    }
}
