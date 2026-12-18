//! Classic DEVS (Discrete Event System Specification) on top of [`des_engine`].
//!
//! A model is built from [`Atomic`] models (`<X, Y, S, δext, δint, λ, ta>`) connected inside
//! [`Coupled`] models (`<X, Y, D, {M_d}, EIC, EOC, IC>`), possibly nested. [`Simulator`] flattens
//! the hierarchy once and hands every atomic model's next internal transition to the engine as one
//! event in its pending event set, so the engine's clock and run loop drive the model.
//!
//! All models of one simulation exchange one message type `M`; a model library defines it as an
//! enum of its message kinds.
//!
//! ```
//! use des_engine::{MListEventList, SimTime};
//! use devs::{Atomic, Coupled, Network, Observer, Outbox, Port, Simulator};
//!
//! /// Ticks every second.
//! struct Clock {
//!     ticks: u32,
//! }
//!
//! impl Atomic<()> for Clock {
//!     fn time_advance(&self) -> Option<SimTime> {
//!         Some(SimTime::from_seconds(1))
//!     }
//!     fn output(&self, _outbox: &mut Outbox<()>) {}
//!     fn internal_transition(&mut self, _now: SimTime) {
//!         self.ticks += 1;
//!     }
//!     fn external_transition(&mut self, _: SimTime, _: SimTime, _: Port, _: ()) {}
//! }
//!
//! struct Quiet;
//!
//! impl Observer<()> for Quiet {
//!     fn warm_up_ended(&mut self, _now: SimTime, _network: &Network<()>) {}
//!     fn week_passed(&mut self, _now: SimTime, _network: &Network<()>) {}
//! }
//!
//! let mut root = Coupled::new();
//! root.add_atomic(Clock { ticks: 0 });
//! let finished = Simulator::new(root, MListEventList::new(), Quiet)
//!     .run(SimTime::from_seconds(10), SimTime::ZERO);
//!
//! assert_eq!(finished.network().models::<Clock>().next().unwrap().ticks, 10);
//! ```

mod coupled;
mod model;
mod network;
mod simulator;

pub use coupled::{Child, Coupled};
pub use model::{Atomic, Outbox, Port};
pub use network::Network;
pub use simulator::{Finished, Observed, Observer, Simulator};
