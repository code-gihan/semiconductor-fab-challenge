//! Events (SharpSim `IEvent`, `TimeDelayEvent`).

use crate::simulation::Simulation;
use crate::time::SimTime;

/// Work to run later against the simulation (SharpSim `Action` callbacks).
pub type Action<H> = Box<dyn FnOnce(&mut Simulation<H>)>;

/// Something that happens at one point in simulated time (SharpSim `IEvent`).
///
/// A model's events usually hold a [`NodeRef`](crate::NodeRef) to the node they act on, which is
/// what SharpSim's `Event<TNode>` base class carries.
pub trait Event<H> {
    fn time(&self) -> SimTime;

    /// Runs the event. It is consumed, so it can move itself into a follow-up [`Action`].
    fn execute(self: Box<Self>, sim: &mut Simulation<H>);
}

/// Runs its callbacks in order when it fires (SharpSim `TimeDelayEvent`).
pub struct TimeDelayEvent<H> {
    time: SimTime,
    callbacks: Vec<Action<H>>,
}

impl<H> TimeDelayEvent<H> {
    pub fn new(time: impl Into<SimTime>, callbacks: Vec<Action<H>>) -> Self {
        Self {
            time: time.into(),
            callbacks,
        }
    }
}

impl<H> Event<H> for TimeDelayEvent<H> {
    fn time(&self) -> SimTime {
        self.time
    }

    fn execute(self: Box<Self>, sim: &mut Simulation<H>) {
        for callback in self.callbacks {
            callback(sim);
        }
    }
}
