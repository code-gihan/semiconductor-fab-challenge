//! Discrete-event simulation engine: a Rust port of [SharpSim](https://github.com/kwoo-lee/SharpSim).
//!
//! It provides the core building blocks (events, a pending event set, a simulation clock and
//! nodes) and leaves the domain model to you.
//!
//! ```
//! use des_engine::{EventList, History, SimTime, Simulation};
//!
//! struct NoHistory;
//!
//! impl History for NoHistory {
//!     fn initialize_report(&mut self, _now: SimTime) {}
//!     fn report_weekly(&mut self, _now: SimTime) {}
//! }
//!
//! let mut sim = Simulation::new(EventList::new(), NoHistory);
//! sim.delay(5, vec![Box::new(|sim| println!("[t={}] hello", sim.now()))]);
//! sim.delay(10, vec![Box::new(|sim| println!("[t={}] world!", sim.now()))]);
//! sim.run(100);
//!
//! assert_eq!(sim.now(), SimTime::from_seconds(10));
//! ```
//!
//! See `examples/demo.rs` for a model with nodes, and `docs/sharpsim-port.md` at the repository
//! root for how the port maps to SharpSim.

mod event;
mod event_list;
pub mod math;
mod node;
mod simulation;
mod time;

pub use event::{Action, Event, TimeDelayEvent};
pub use event_list::{EventId, EventList, MListEventList, MultiTierMListEventList, PendingEventSet};
pub use math::distribution::{Distribution, DistributionError, DistributionType};
pub use math::random::Random;
pub use math::statistics;
pub use node::{NodeRef, SimNode, SimNodeBase, SimObject};
pub use simulation::{History, Simulation};
pub use time::SimTime;

/// Version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
