//! SMT2020 semiconductor fab simulation (Kopp et al., 2020) as DEVS models
//! run on the des-engine.
//!
//! ```no_run
//! use smt2020::{Config, Dataset, Report, SimTime, Simulation};
//!
//! let dataset = Dataset::load("data/SMT2020/AutoSched/dataset 1")?;
//! let config = Config { warmup: SimTime::from_days(365), ..Config::default() };
//! let run = Simulation::new(&dataset, &config, |_week| {})?.run(SimTime::from_days(4 * 365))?;
//! println!("{}", run.report(Report::Products));
//! # Ok::<(), smt2020::Error>(())
//! ```

/// Gives an enum of the public API or the input tables its names: `name()`,
/// `ALL` and `FromStr`, from one list, so that every host language uses the
/// same names.
macro_rules! names {
    ($type:ident { $($variant:ident => $name:literal),+ $(,)? }) => {
        impl $type {
            pub const ALL: &'static [$type] = &[$($type::$variant),+];

            pub fn name(self) -> &'static str {
                match self {
                    $($type::$variant => $name),+
                }
            }
        }

        impl std::str::FromStr for $type {
            type Err = crate::Error;

            fn from_str(name: &str) -> crate::Result<Self> {
                Self::ALL.iter().copied().find(|value| value.name() == name).ok_or_else(|| {
                    let names: Vec<&str> = Self::ALL.iter().map(|value| value.name()).collect();
                    crate::Error::new(format!(
                        "unknown {} {name:?}; expected one of: {}",
                        stringify!($type),
                        names.join(", ")
                    ))
                })
            }
        }
    };
}

mod dataset;
mod error;
mod lot;
mod model;
mod random;
mod simulation;
mod strategy;
mod table;

pub use dataset::{Dataset, Rank, Tables};
pub use des_engine::SimTime;
pub use error::{Error, Result};
pub use simulation::{Config, Report, Run, Simulation, Week};
pub use strategy::Strategy;
pub use table::{Column, Table};

/// `count` times `time`, in exact integer milliseconds.
pub(crate) fn times(time: SimTime, count: i64) -> SimTime {
    SimTime::from_milliseconds(time.as_milliseconds() * count)
}
