use std::any::Any;
use std::rc::Rc;

use des_engine::{Event, EventId, History, NodeRef, SimTime, Simulation};

use crate::coupled::{Coupled, Target};
use crate::model::{Atomic, Outbox, Port};

/// The flattened atomic models of a running simulation, and the root coordinator that moves
/// messages between them.
///
/// Every model with a finite time advance owns exactly one event in the engine's pending event
/// set, due at its next internal transition `tN = tL + ta(s)`. A transition that changes `tN` takes
/// that event back and schedules a new one, and a passive model has none, so the pending event set
/// never holds more events than there are models.
pub struct Network<M> {
    /// `routes[model][out_port]`: receivers of each output port, fixed after the build.
    routes: Vec<Vec<Vec<Target>>>,
    models: Models<M>,
    outbox: Outbox<M>,
}

/// The atomic models with their last transition times `tL` and their engine events.
struct Models<M> {
    models: Vec<Box<dyn Atomic<M>>>,
    last_transition: Vec<SimTime>,
    scheduled: Vec<Option<EventId>>,
    transitions: u64,
}

impl<M: Clone + 'static> Network<M> {
    pub(crate) fn new(root: Coupled<M>) -> Self {
        let flat = root.flatten();
        let count = flat.models.len();
        Self {
            routes: flat.routes,
            models: Models {
                models: flat.models,
                last_transition: vec![SimTime::ZERO; count],
                scheduled: vec![None; count],
                transitions: 0,
            },
            outbox: Outbox::new(),
        }
    }

    /// Schedules the first internal transition of every model, `ta` after time zero.
    pub(crate) fn start<H: History + 'static>(this: &NodeRef<Self>, sim: &mut Simulation<H>) {
        let models = &mut this.borrow_mut().models;
        for model in 0..models.models.len() {
            models.reschedule(this, model, sim);
        }
    }

    /// Number of transitions (internal and external) executed so far.
    pub fn transitions(&self) -> u64 {
        self.models.transitions
    }

    /// Read-only view of every atomic model of type `T`, in depth-first insertion order of the
    /// coupled model.
    pub fn models<T: Atomic<M>>(&self) -> impl Iterator<Item = &T> {
        self.models
            .models
            .iter()
            .filter_map(|model| (model.as_ref() as &dyn Any).downcast_ref::<T>())
    }

    /// One simulation cycle at the imminent model's `tN`: its outputs `λ`, its `δint`, then `δext`
    /// at every receiver of those outputs.
    fn fire<H: History + 'static>(this: &NodeRef<Self>, imminent: usize, sim: &mut Simulation<H>) {
        let now = sim.now();
        let mut network = this.borrow_mut();
        let network = &mut *network;
        let models = &mut network.models;
        // The engine has just handed over this model's event.
        models.scheduled[imminent] = None;
        models.models[imminent].output(&mut network.outbox);
        models.models[imminent].internal_transition(now);
        models.complete(this, imminent, sim);

        let mut messages = network.outbox.take();
        for (port, message) in messages.drain(..) {
            let receivers = receivers(&network.routes, imminent, port);
            if let Some((last, others)) = receivers.split_last() {
                for target in others {
                    models.deliver(this, *target, message.clone(), sim);
                }
                models.deliver(this, *last, message, sim);
            }
        }
        network.outbox.restore(messages);
    }
}

fn receivers(routes: &[Vec<Vec<Target>>], model: usize, port: Port) -> &[Target] {
    routes[model].get(port as usize).map_or(&[], Vec::as_slice)
}

impl<M: Clone + 'static> Models<M> {
    fn deliver<H: History + 'static>(
        &mut self,
        network: &NodeRef<Network<M>>,
        target: Target,
        message: M,
        sim: &mut Simulation<H>,
    ) {
        let now = sim.now();
        let elapsed = now - self.last_transition[target.model];
        self.models[target.model].external_transition(now, elapsed, target.port, message);
        self.complete(network, target.model, sim);
    }

    fn complete<H: History + 'static>(
        &mut self,
        network: &NodeRef<Network<M>>,
        model: usize,
        sim: &mut Simulation<H>,
    ) {
        self.last_transition[model] = sim.now();
        self.transitions += 1;
        self.reschedule(network, model, sim);
    }

    /// Moves the model's engine event to its new `tN`, or takes it back when the model turned
    /// passive. An event already due at `tN` stays where it is.
    fn reschedule<H: History + 'static>(
        &mut self,
        network: &NodeRef<Network<M>>,
        model: usize,
        sim: &mut Simulation<H>,
    ) {
        let next = self.models[model]
            .time_advance()
            .map(|ta| self.last_transition[model] + ta);
        let scheduled = self.scheduled[model];
        if scheduled.map(EventId::time) == next {
            return;
        }
        if let Some(id) = scheduled {
            let taken_back = sim.cancel(id);
            debug_assert!(taken_back, "the model's event is still pending");
        }
        self.scheduled[model] = next.map(|time| {
            sim.schedule(Transition {
                time,
                network: Rc::clone(network),
                model,
            })
        });
    }
}

/// The engine event of one model's next internal transition.
struct Transition<M> {
    time: SimTime,
    network: NodeRef<Network<M>>,
    model: usize,
}

impl<M: Clone + 'static, H: History + 'static> Event<H> for Transition<M> {
    fn time(&self) -> SimTime {
        self.time
    }

    fn execute(self: Box<Self>, sim: &mut Simulation<H>) {
        Network::fire(&self.network, self.model, sim);
    }
}
