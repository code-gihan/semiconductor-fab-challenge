//! Static data of one SMT2020 fab model: tool groups, products with their
//! routes, setups, downtimes, transport times, the lot release plan and the
//! initial work in process.
//!
//! A dataset is built from its input [`Tables`], which come from the
//! AutoSched AP text model (`*.asd` folder) that accompanies the SMT2020
//! testbed and is the exact input behind the published AutoSched reports, or
//! from tables a user edited.

mod autosched;
mod build;
mod sheet;
mod tables;

use std::collections::HashMap;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use des_engine::SimTime;

use crate::error::{Error, Result};
pub use tables::Tables;

/// The files of dataset 1's AutoSched model that [`Dataset::hvlm`] reads, as
/// published, in `data/HVLM_Model.asd`.
macro_rules! hvlm_files {
    ($($file:literal),+) => {
        [$(($file, include_bytes!(concat!("../../data/HVLM_Model.asd/", $file)).as_slice())),+]
    };
}
const HVLM_FILES: [(&str, &[u8]); 13] = hvlm_files!(
    "options.def", "tool.txt", "part.txt", "order.txt", "WIP.txt", "setup.txt", "setupgrp.txt",
    "fromto.txt", "downcal.txt", "pmcal.txt", "attach.txt", "route_3.txt", "route_4.txt"
);

/// The static model data of one SMT2020 dataset. Cloning shares the data.
#[derive(Clone)]
pub struct Dataset(Arc<Data>);

/// Contents of a [`Dataset`]; its fields are internal to the crate.
pub struct Data {
    pub(crate) name: String,
    /// Simulation time zero in milliseconds since 1970-01-01.
    pub(crate) start_date: i64,
    pub(crate) areas: Vec<String>,
    pub(crate) tool_groups: Vec<ToolGroupSpec>,
    pub(crate) products: Vec<ProductSpec>,
    pub(crate) orders: Vec<OrderSpec>,
    /// Setup durations keyed by (current setup, new setup); a missing current
    /// setup means "from any setup".
    pub(crate) setup_times: HashMap<(Option<SetupId>, SetupId), Distribution>,
    /// Minimum run length of a setup for [`Rule::MinimumRun`].
    pub(crate) min_runs: HashMap<SetupId, u32>,
    /// Travel times between locations; pairs without an entry take no time.
    pub(crate) transport: HashMap<(LocationId, LocationId), Distribution>,
}

impl Dataset {
    /// Loads the AutoSched model at `path`: the folder holding `options.def`
    /// or any folder containing exactly one such model folder.
    pub fn load(path: impl AsRef<Path>) -> Result<Dataset> {
        let folder = find_model_folder(path.as_ref())?;
        Dataset::from_tables(&file_stem(&folder), read_tables(&folder)?)
    }

    /// Builds a dataset from the files of an AutoSched model keyed by file
    /// name.
    pub fn from_files(name: &str, files: &HashMap<String, Vec<u8>>) -> Result<Dataset> {
        Dataset::from_reader(name, |file| Ok(files.get(file).cloned()))
    }

    /// Builds a dataset from the files of an AutoSched model that `read`
    /// returns by name, `None` for a file it does not have, for hosts without
    /// a file system such as WebAssembly. Only the files the model uses are
    /// read.
    pub fn from_reader(name: &str, mut read: impl FnMut(&str) -> Result<Option<Vec<u8>>>) -> Result<Dataset> {
        let tables = autosched::parse(&mut |file| {
            read(file)?.ok_or_else(|| Error::new(format!("{file}: file not provided")))
        })?;
        Dataset::from_tables(name, tables)
    }

    /// SMT2020 dataset 1 (`HVLM_Model`, high volume and low mix), which this
    /// crate carries: the fab the site runs and the ranking scores, built from
    /// the same bytes in both.
    pub fn hvlm() -> Result<Dataset> {
        Dataset::from_reader("HVLM_Model", |file| {
            Ok(HVLM_FILES.iter().find(|(name, _)| *name == file).map(|(_, bytes)| bytes.to_vec()))
        })
    }

    /// Builds a dataset from input tables, such as those [`Tables::load`]
    /// reads and a user edited, after checking them.
    pub fn from_tables(name: &str, tables: Tables) -> Result<Dataset> {
        Ok(Dataset(Arc::new(build::build(name.to_owned(), tables)?)))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn tool_group_count(&self) -> usize {
        self.tool_groups.len()
    }

    pub fn tool_count(&self) -> usize {
        self.tool_groups.iter().map(|group| group.tools.len()).sum()
    }

    pub fn product_names(&self) -> impl Iterator<Item = &str> {
        self.products.iter().map(|product| product.name.as_str())
    }

    /// The simulation time of a date in AutoSched's format,
    /// `MM/DD/YYYY HH:MM:SS`; time zero is the `start_date` of the table `fab`.
    pub fn time_of(&self, date: &str) -> Result<SimTime> {
        let date = sheet::parse_date(date).ok_or_else(|| Error::new(format!("{date:?} is not a date")))?;
        Ok(SimTime::from_milliseconds(date - self.start_date))
    }
}

fn file_stem(path: &Path) -> String {
    path.file_stem().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

impl Deref for Dataset {
    type Target = Data;

    fn deref(&self) -> &Data {
        &self.0
    }
}

impl Tables {
    /// Reads the input tables of the AutoSched model at `path`, found as
    /// [`Dataset::load`] finds it, to edit them before
    /// [`Dataset::from_tables`] builds a dataset from them.
    pub fn load(path: impl AsRef<Path>) -> Result<Tables> {
        read_tables(&find_model_folder(path.as_ref())?)
    }
}

/// The input tables of the AutoSched model in `folder`.
fn read_tables(folder: &Path) -> Result<Tables> {
    autosched::parse(&mut |file| {
        std::fs::read(folder.join(file))
            .map_err(|error| Error::new(format!("{}: {error}", folder.join(file).display())))
    })
}

fn find_model_folder(path: &Path) -> Result<PathBuf> {
    fn search(folder: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
        if folder.join("options.def").is_file() {
            found.push(folder.to_path_buf());
            return Ok(());
        }
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                search(&path, found)?;
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    search(path, &mut found).map_err(|error| Error::new(format!("{}: {error}", path.display())))?;
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(Error::new(format!("{}: no AutoSched model (options.def) found", path.display()))),
        _ => Err(Error::new(format!("{}: more than one AutoSched model found", path.display()))),
    }
}

/// Declares a compact number for the names of one kind, in the order the
/// names first appear.
macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
        pub(crate) struct $name(u32);

        impl $name {
            pub fn new(index: usize) -> Self {
                $name(u32::try_from(index).expect(concat!(stringify!($name), " exceeds u32")))
            }
        }
    };
}

/// Declares a compact index into one of the dataset's lists.
macro_rules! index_type {
    ($(#[$doc:meta])* $name:ident) => {
        id_type!($(#[$doc])* $name);

        impl $name {
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

index_type!(
    /// Index into [`Dataset::areas`].
    AreaId
);
id_type!(
    /// Number of a location of tool groups.
    LocationId
);
id_type!(
    /// Number of a setup of tools.
    SetupId
);
index_type!(
    /// Index into [`Dataset::tool_groups`].
    ToolGroupId
);
index_type!(
    /// Index into [`Dataset::products`].
    ProductId
);
index_type!(
    /// Position of a step in its product's route.
    StepIndex
);

/// A random duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Distribution {
    Constant(SimTime),
    /// Uniform on `[mean - half_width, mean + half_width]`.
    Uniform {
        mean: SimTime,
        half_width: SimTime,
    },
    Exponential {
        mean: SimTime,
    },
}

impl Distribution {
    pub fn mean(self) -> SimTime {
        match self {
            Distribution::Constant(value) => value,
            Distribution::Uniform { mean, .. } | Distribution::Exponential { mean } => mean,
        }
    }

    /// The input table columns of the distribution: name, mean and offset in milliseconds.
    pub fn columns(self) -> (String, i64, i64) {
        let (name, mean, offset) = match self {
            Distribution::Constant(value) => ("constant", value, SimTime::ZERO),
            Distribution::Uniform { mean, half_width } => ("uniform", mean, half_width),
            Distribution::Exponential { mean } => ("exponential", mean, SimTime::ZERO),
        };
        (name.to_owned(), mean.as_milliseconds(), offset.as_milliseconds())
    }
}

/// A probability held exactly in parts per million.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Probability(u32);

impl Probability {
    pub const ONE: Probability = Probability(1_000_000);

    pub fn from_parts_per_million(parts: u32) -> Self {
        Probability(parts.min(Self::ONE.0))
    }

    pub fn parts_per_million(self) -> u32 {
        self.0
    }

    /// The expected part of `time` taken with this probability, to the millisecond.
    pub fn expected(self, time: SimTime) -> SimTime {
        SimTime::from_milliseconds((time.as_milliseconds() * i64::from(self.0) + i64::from(Self::ONE.0 / 2)) / i64::from(Self::ONE.0))
    }
}

/// Lot selection rule of a tool group (`RULE` in `tool.txt`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// `rule_HotLotFIRST`: the first lot of the ranking is chosen. Tool
    /// reservation by lots flagged `HOTLOT` is used by no SMT2020 dataset and
    /// is rejected when loading.
    HotLotFirst,
    /// `rule_LSSU`: as the ranking, but a tool keeps its setup until the
    /// minimum run length of that setup is reached (setup avoidance).
    MinimumRun,
}

names!(Rule {
    HotLotFirst => "hot_lot_first",
    MinimumRun => "minimum_run",
});

/// A lot ranking criterion (`FWLRANK` in `tool.txt`); a tool group applies
/// its criteria lexicographically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rank {
    /// `rank_HP`: higher lot priority first.
    Priority,
    /// `rank_RSETUP`: shorter setup time on the tool first.
    LeastSetup,
    /// `rank_FIFO`: earlier arrival at the tool group first.
    Fifo,
    /// `rank_CR`: smaller critical ratio first.
    CriticalRatio,
    /// QTCR of the CQT study: lots inside a critical queue time window by
    /// their critical ratio with respect to the window, others last.
    QueueTimeCriticalRatio,
    /// QTS of the CQT study: lots inside a critical queue time window by
    /// their slack with respect to the window, others last.
    QueueTimeSlack,
}

names!(Rank {
    Priority => "priority",
    LeastSetup => "least_setup",
    Fifo => "fifo",
    CriticalRatio => "critical_ratio",
    QueueTimeCriticalRatio => "queue_time_critical_ratio",
    QueueTimeSlack => "queue_time_slack",
});

/// Tool choice when several idle tools can take a lot (`WAKERESRANK`);
/// ties go to the tool that has been idle the longest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    /// No criterion: the tool that has been idle the longest, which spreads
    /// the work evenly over the tools as AutoSched does.
    LongestIdle,
    /// `wake_LeastSetupTime`: the idle tool with the shortest setup time.
    LeastSetupTime,
}

names!(Wake {
    LongestIdle => "longest_idle",
    LeastSetupTime => "least_setup_time",
});

/// Condition for lots to share a batch (`BATCHCRITF`); all must hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::enum_variant_names, reason = "named after AutoSched's crit_same* criteria")]
pub enum BatchCriterion {
    /// `crit_sameroutestep`: same route and step.
    SameRouteStep,
    /// `crit_samepartfam`: same product family.
    SameProductFamily,
    /// `crit_samestepname`: same step name.
    SameStepName,
}

names!(BatchCriterion {
    SameRouteStep => "same_route_step",
    SameProductFamily => "same_product_family",
    SameStepName => "same_step_name",
});

pub(crate) struct ToolGroupSpec {
    pub name: String,
    pub tools: Vec<String>,
    pub area: AreaId,
    pub location: LocationId,
    pub load: SimTime,
    pub unload: SimTime,
    /// Lots a tool holds at once (`STNCAP`); above 1 the tool cascades.
    pub capacity: u32,
    /// Batch compatibility; empty for tool groups that do not batch.
    pub batching: Vec<BatchCriterion>,
    pub rule: Rule,
    pub ranks: Vec<Rank>,
    pub wake: Wake,
    pub downtimes: Vec<DowntimeKind>,
}

pub(crate) struct ProductSpec {
    pub name: String,
    pub family: String,
    pub route: String,
    pub steps: Vec<StepSpec>,
}

#[derive(Clone)]
pub(crate) struct StepSpec {
    pub name: String,
    pub tool_group: ToolGroupId,
    pub process_time: Distribution,
    pub unit: ProcessUnit,
    /// Cascade interval between consecutive lots (`BatchInterval`) or wafers
    /// (`PartInterval`) on tools with capacity above 1.
    pub interval: Option<SimTime>,
    pub batch: Option<BatchSize>,
    pub setup: Option<StepSetup>,
    /// Lot-to-lens dedication: the tool used here must also process the given later step.
    pub save_tool_for: Option<StepIndex>,
    pub rework: Option<Rework>,
    /// Probability that a lot is processed at this step at all (`StepPercent`).
    pub sampling: Probability,
    pub queue_time: Option<QueueTimeLimit>,
}

/// What one process time sample covers (`PTPER`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProcessUnit {
    Lot,
    Wafer,
    Batch,
}

names!(ProcessUnit {
    Lot => "lot",
    Wafer => "wafer",
    Batch => "batch",
});

/// Batch size limits in wafers (`BATCHMN`, `BATCHMX`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BatchSize {
    pub min: u32,
    pub max: u32,
}

#[derive(Clone)]
pub(crate) struct StepSetup {
    pub setup: SetupId,
    /// `WHEN = always`: set up even if the tool already has this setup.
    pub always: bool,
    /// Setup time of the step, used when [`Data::setup_times`] has no entry.
    pub time: Option<Distribution>,
}

#[derive(Clone)]
pub(crate) struct Rework {
    pub probability: Probability,
    /// Step the reworked lot returns to.
    pub step: StepIndex,
}

/// Critical queue time: from the end of processing at this step to the start
/// of processing at `until`, at most `limit` may pass. Segments of a route do
/// not overlap (Kopp et al. 2020, CQT study, section 2).
#[derive(Clone)]
pub(crate) struct QueueTimeLimit {
    pub until: StepIndex,
    pub limit: SimTime,
}

/// A lot release, possibly repeated at a fixed interval.
pub(crate) struct OrderSpec {
    pub product: ProductId,
    pub priority: u32,
    pub wafers: u32,
    /// Release time; also the start of the lot's cycle time.
    pub start: SimTime,
    pub due: SimTime,
    /// First step to perform: 0 for new lots, the current step for initial WIP.
    pub step: StepIndex,
    pub repeat: Option<Repeat>,
}

/// Releases `every` apart, `count` of them or without end; the k-th lot
/// (k ≥ 2) is named `LOT_k` and its release and due date are shifted by
/// `(k - 1) · every`.
pub(crate) struct Repeat {
    pub every: SimTime,
    pub count: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DowntimeKind {
    /// Unscheduled failures in calendar time, interrupting processing.
    Breakdown { first: Distribution, time_to_failure: Distribution, repair: Distribution },
    /// Preventive maintenance every `every` time or processed wafers.
    Maintenance { first: Interval, every: Interval, duration: Distribution },
}

/// Distance between maintenance events: calendar time or processed wafers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Interval {
    SimTime(SimTime),
    Wafers(u64),
}

#[cfg(test)]
mod tests;
