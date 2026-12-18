//! Model objects and nodes (SharpSim `SimObject`, `ISimNode`, `SimNode`).

use std::any::type_name;
use std::cell::RefCell;
use std::rc::Rc;

use crate::simulation::Simulation;
use crate::time::SimTime;

/// Shared handle to a node. Events keep one to reach the node they act on.
///
/// Nodes that point at each other should hold a [`Weak`](std::rc::Weak) in one direction, or the
/// pair is never freed.
pub type NodeRef<N> = Rc<RefCell<N>>;

/// Anything in the model with an id and a name (SharpSim `SimObject`).
pub trait SimObject {
    fn id(&self) -> i32;

    fn name(&self) -> &str;

    /// `[TypeName] Id: 1, Name: Machine1`, the text of SharpSim's `ToString`.
    fn describe(&self) -> String {
        format!(
            "[{}] Id: {}, Name: {}",
            short_type_name::<Self>(),
            self.id(),
            self.name()
        )
    }
}

/// A model component registered with [`Simulation::add_node`] (SharpSim `ISimNode`).
pub trait SimNode<H>: SimObject {
    /// Called by [`Simulation::run`] before the first event. `this` is the node's own handle, so the
    /// node can schedule events that point back at it.
    fn initialize(this: &NodeRef<Self>, sim: &mut Simulation<H>)
    where
        Self: Sized;
}

/// The state SharpSim's `SimNode` base class keeps: the entities at the node, and its current state
/// with the time that state was entered. Embed it in a node and delegate to it.
#[derive(Clone, Debug)]
pub struct SimNodeBase<S, E> {
    id: i32,
    name: String,
    /// Entities currently at the node.
    pub entities: Vec<E>,
    state: Option<S>,
    last_state_updated_time: SimTime,
}

impl<S, E> SimNodeBase<S, E> {
    pub fn new(id: i32, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            entities: Vec::new(),
            state: None,
            last_state_updated_time: SimTime::ZERO,
        }
    }

    pub fn id(&self) -> i32 {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn state(&self) -> Option<&S> {
        self.state.as_ref()
    }

    pub fn last_state_updated_time(&self) -> SimTime {
        self.last_state_updated_time
    }

    /// Empties the entities and resets the state timestamp. Call it from [`SimNode::initialize`].
    pub fn initialize(&mut self) {
        self.last_state_updated_time = SimTime::ZERO;
        self.entities.clear();
    }

    pub fn set_state(&mut self, now: SimTime, new_state: S) {
        self.state = Some(new_state);
        self.last_state_updated_time = now;
    }
}

/// `Machine` for `my_model::Machine<my_model::Job>`.
fn short_type_name<T: ?Sized>() -> &'static str {
    let full = type_name::<T>();
    let path = full.split('<').next().unwrap_or(full);
    path.rsplit("::").next().unwrap_or(path)
}
