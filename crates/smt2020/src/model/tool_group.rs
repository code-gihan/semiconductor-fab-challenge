use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use des_engine::SimTime;
use devs::{Atomic, Outbox, Port};

use super::dispatch::{Offer, Selection, Selector, Waiting};
use super::{FabData, FabMessage, Floor, Job};
use crate::dataset::Wake;
use crate::lot::Lot;
use crate::strategy::Strategy;

/// Input port: lots arriving at the tool group.
pub(crate) const ARRIVAL: Port = 0;
/// Input port: offers and withdrawals of the tools.
pub(crate) const STATUS: Port = 1;

/// Order in which idle tools are woken: (setup time, time of the offer, tool).
type WakeKey = (SimTime, SimTime, usize);

/// Output port assigning jobs to tool `tool`.
pub(crate) fn assign_port(tool: usize) -> Port {
    tool as Port
}

/// SimTime integrals of a tool group's queue length (lot·ms), apart for the lots
/// waiting for the one tool their lot-to-lens dedication saved: AutoSched
/// keeps those off the family wait list it reports (`FWLAVG`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QueueIntegral {
    /// Lots waiting for any tool of the group.
    pub group: i128,
    /// Lots waiting for their dedicated tool.
    pub dedicated: i128,
}

impl QueueIntegral {
    pub fn since(&self, start: &QueueIntegral) -> QueueIntegral {
        QueueIntegral { group: self.group - start.group, dedicated: self.dedicated - start.dedicated }
    }
}

/// Whether `lot` waits for the one tool its lot-to-lens dedication saved.
fn is_dedicated(lot: &Lot) -> bool {
    lot.dedications.tool_for(lot.step).is_some()
}

/// The queue in front of a tool group and its dispatcher.
///
/// A tool that can start one more job offers itself; the tool group answers
/// with the job its selection yields, or keeps the offer. As in AutoSched, an
/// arriving lot goes to an idle tool: the first idle offering tool that may
/// process it and finds a job, in the order of the group's wake rule and then
/// of the time they offered (the longest idle first). A tool that still holds
/// a job (a cascading tool) chooses only when it offers, and offers anew once
/// it is idle. Hence no idle offering tool ever has a job it could take,
/// unless the strategy holds it: a lot held before may be free to start by
/// now, so the idle tools that may process an arriving lot choose, in the
/// same order, until one finds nothing to start. Assignments take no time.
pub(crate) struct ToolGroup {
    data: Arc<FabData>,
    floor: Rc<Floor>,
    group: usize,
    now: SimTime,
    arrivals: u64,
    queue: Vec<Waiting>,
    /// Lots of the queue waiting for their dedicated tool.
    dedicated: usize,
    queue_integral: QueueIntegral,
    /// The offer of each tool and when it was made.
    offers: Vec<Option<(Offer, SimTime)>>,
    /// The idle offering tools as (offered at, tool): the longest idle first.
    idle: BTreeSet<(SimTime, usize)>,
    assignments: Vec<(Port, FabMessage)>,
}

impl ToolGroup {
    pub fn new(data: Arc<FabData>, floor: Rc<Floor>, group: usize) -> Self {
        let tools = data.dataset.tool_groups[group].tools.len();
        ToolGroup {
            data,
            floor,
            group,
            now: SimTime::ZERO,
            arrivals: 0,
            queue: Vec::new(),
            dedicated: 0,
            queue_integral: QueueIntegral::default(),
            offers: vec![None; tools],
            idle: BTreeSet::new(),
            assignments: Vec::new(),
        }
    }

    /// SimTime integrals of the queue length up to `now`.
    pub fn queue_integral_at(&self, now: SimTime) -> QueueIntegral {
        let elapsed = i128::from((now - self.now).as_milliseconds());
        QueueIntegral {
            group: self.queue_integral.group + (self.queue.len() - self.dedicated) as i128 * elapsed,
            dedicated: self.queue_integral.dedicated + self.dedicated as i128 * elapsed,
        }
    }

    fn advance(&mut self, now: SimTime) {
        self.queue_integral = self.queue_integral_at(now);
        self.now = now;
    }

    fn selector(&self, tool: usize, offer: Offer) -> Selector<'_> {
        Selector::new(&self.data, &self.floor, self.group, tool as u32, offer, self.now)
    }

    /// Lets offering `tool` select a job and assigns it; false if it found none.
    fn dispatch(&mut self, tool: usize) -> bool {
        let Some((offer, _)) = self.offers[tool] else { return false };
        let Some(selection) = self.selector(tool, offer).select(&self.queue) else { return false };
        let job = match selection {
            Selection::Lot(index) => Job::Lot(self.queue.swap_remove(index).lot),
            Selection::Batch(indices) => {
                // The batch keeps the rank order: its first lot leads the batch.
                let lots = indices.iter().map(|&index| self.queue[index].lot.clone()).collect();
                let mut taken = vec![false; self.queue.len()];
                indices.iter().for_each(|&index| taken[index] = true);
                let mut taken = taken.into_iter();
                self.queue.retain(|_| !taken.next().expect("one flag per queued lot"));
                Job::Batch(lots)
            }
        };
        self.dedicated -= job.lots().iter().filter(|lot| is_dedicated(lot)).count();
        job.lots().iter().for_each(|lot| self.floor.leave(self.group, lot));
        self.set_offer(tool, None);
        self.assignments.push((assign_port(tool), FabMessage::Job(job)));
        true
    }

    /// Records the offer of `tool`, made now, or its absence.
    fn set_offer(&mut self, tool: usize, offer: Option<Offer>) {
        if let Some((previous, since)) = self.offers[tool]
            && previous.idle
        {
            self.idle.remove(&(since, tool));
        }
        if offer.is_some_and(|offer| offer.idle) {
            self.idle.insert((self.now, tool));
        }
        self.offers[tool] = offer.map(|offer| (offer, self.now));
    }

    /// The wake key of the idle offering tool to wake next for `lot`: the
    /// smallest key above `after` among the tools that may process the lot.
    /// The key is (setup time under `wake_LeastSetupTime`, else zero; time of
    /// the offer; tool), so ties go to the longest idle tool.
    fn next_to_wake(&self, lot: &Lot, after: Option<WakeKey>) -> Option<WakeKey> {
        let least_setup = self.data.dataset.tool_groups[self.group].wake == Wake::LeastSetupTime;
        let mut keys = self.idle.iter().filter_map(|&(since, tool)| {
            let (offer, _) = self.offers[tool].expect("idle tools offer");
            let selector = self.selector(tool, offer);
            if !selector.eligible(lot) {
                return None;
            }
            let key = (if least_setup { selector.setup_time(lot) } else { SimTime::ZERO }, since, tool);
            after.is_none_or(|after| key > after).then_some(key)
        });
        // The idle set is in (time of the offer, tool) order, so without a
        // wake rule the first key is the smallest.
        if least_setup { keys.min() } else { keys.next() }
    }
}

impl Atomic<FabMessage> for ToolGroup {
    fn time_advance(&self) -> Option<SimTime> {
        (!self.assignments.is_empty()).then_some(SimTime::ZERO)
    }

    fn output(&self, outbox: &mut Outbox<FabMessage>) {
        for (port, message) in &self.assignments {
            outbox.send(*port, message.clone());
        }
    }

    fn internal_transition(&mut self, now: SimTime) {
        self.advance(now);
        self.assignments.clear();
    }

    fn external_transition(&mut self, now: SimTime, _elapsed: SimTime, _port: Port, message: FabMessage) {
        self.advance(now);
        match message {
            FabMessage::Lot(mut lot) => {
                lot.arrived = now;
                self.arrivals += 1;
                self.dedicated += usize::from(is_dedicated(&lot));
                self.floor.arrive(self.group, &lot);
                self.queue.push(Waiting { lot: lot.clone(), seq: self.arrivals });
                // Without a hold no idle offering tool had a job before the
                // arrival, so the first tool that finds one takes the lot, and
                // the others find none. With a hold, a tool that may process
                // the lot and finds nothing holds the lot and every other.
                let holds = self.data.strategy.as_ref().is_some_and(Strategy::holds);
                let mut after = None;
                while let Some(key) = self.next_to_wake(&lot, after) {
                    let started = self.dispatch(key.2);
                    if (started && !holds) || (!started && holds) {
                        break;
                    }
                    after = Some(key);
                }
            }
            FabMessage::Offer { tool, offer } => {
                self.set_offer(tool as usize, Some(offer));
                self.dispatch(tool as usize);
            }
            FabMessage::Withdraw { tool } => self.set_offer(tool as usize, None),
            FabMessage::Job(_) | FabMessage::Record(_) => unreachable!("tool groups receive lots and tool status"),
        }
    }
}
