//! The lot: the entity that flows through the fab as a DEVS message.

use std::sync::Arc;

use des_engine::SimTime;

use crate::dataset::{LocationId, ProductId, StepIndex};

/// A lot of wafers with its route position and its attributes.
#[derive(Clone, Debug)]
pub(crate) struct Lot {
    pub product: ProductId,
    pub priority: u32,
    pub wafers: u32,
    /// Release time, start of the lot's cycle time.
    pub start: SimTime,
    pub due: SimTime,
    /// The step the lot is going to, waiting for, or being processed at.
    pub step: StepIndex,
    /// Where the lot is; `None` before it reached its first tool group.
    pub location: Option<LocationId>,
    /// When the lot left its previous step; start of the current step's cycle time.
    pub step_started: SimTime,
    /// Arrival at the queue of the current tool group.
    pub arrived: SimTime,
    /// The lot's last processing.
    pub processing: Processing,
    /// Raw processing time of the steps processed so far, reworked steps
    /// again: the base of the lot's flow factor.
    pub raw_time: SimTime,
    /// The critical queue time segment the lot is in, if any.
    pub queue_time: Option<QueueTimeWindow>,
    pub dedications: Dedications,
}

/// Where and when a lot was processed: `start` is the start of processing
/// (after setup and loading), `finish` its end (before unloading).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Processing {
    pub tool: u32,
    pub start: SimTime,
    pub finish: SimTime,
}

/// An open critical queue time segment: processing of `until` must start
/// within `limit` after `opened`, the process end of step `from`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct QueueTimeWindow {
    pub from: StepIndex,
    pub until: StepIndex,
    pub opened: SimTime,
    pub limit: SimTime,
}

impl QueueTimeWindow {
    pub fn deadline(&self) -> SimTime {
        self.opened + self.limit
    }
}

/// Lot-to-lens dedications: the tool a later step must use, saved as a lot
/// attribute for the rest of the lot's life (as AutoSched's `StepSaveStn`).
///
/// The list is shared copy-on-write, so copying a lot between models costs a
/// reference count instead of an allocation.
#[derive(Clone, Debug, Default)]
pub(crate) struct Dedications(Option<Arc<Vec<(StepIndex, u32)>>>);

impl Dedications {
    /// Tool (index within its tool group) that `step` must use, if dedicated.
    pub fn tool_for(&self, step: StepIndex) -> Option<u32> {
        let entries = self.0.as_deref()?;
        entries.iter().find(|(target, _)| *target == step).map(|&(_, tool)| tool)
    }

    pub fn save(&mut self, step: StepIndex, tool: u32) {
        let entries = Arc::make_mut(self.0.get_or_insert_with(Default::default));
        match entries.iter_mut().find(|(target, _)| *target == step) {
            Some(entry) => entry.1 = tool,
            None => entries.push((step, tool)),
        }
    }
}
