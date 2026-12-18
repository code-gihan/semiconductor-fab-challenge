use std::collections::VecDeque;
use std::sync::Arc;

use des_engine::SimTime;
use devs::{Atomic, Outbox, Port};

use super::dispatch::Offer;
use super::{FabData, FabMessage, Job, Record, streams};
use crate::dataset::{Distribution, DowntimeKind, Interval, ProcessUnit, SetupId};
use crate::lot::{Lot, Processing};
use crate::random::Random;
use crate::times;

/// Input port: jobs assigned by the tool group.
pub(crate) const JOB: Port = 0;
/// Output port: offers and withdrawals to the tool group.
pub(crate) const STATUS: Port = 0;
/// Output port: lots that finished the step.
pub(crate) const DONE: Port = 1;
/// Output port: critical queue time segments closed, for the transducer.
pub(crate) const RECORD: Port = 2;

/// What a tool is doing. When several activities overlap, as on cascading
/// tools, the tool is in the first of them in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ToolState {
    Down,
    Maintenance,
    Process,
    Setup,
    Unload,
    Load,
    Idle,
}

impl ToolState {
    pub const COUNT: usize = 7;
    pub fn name(self) -> &'static str {
        match self {
            ToolState::Down => "down",
            ToolState::Maintenance => "maintenance",
            ToolState::Process => "process",
            ToolState::Setup => "setup",
            ToolState::Unload => "unload",
            ToolState::Load => "load",
            ToolState::Idle => "idle",
        }
    }
}

/// Counters of a tool since time zero.
#[derive(Clone, Debug, Default)]
pub(crate) struct ToolStatistics {
    /// SimTime spent in each [`ToolState`].
    pub state_time: [SimTime; ToolState::COUNT],
    pub lots: u64,
    pub wafers: u64,
    pub jobs: u64,
    pub setups: u64,
    pub maintenances: u64,
    pub breakdowns: u64,
}

impl ToolStatistics {
    /// Adds the counts of `other`.
    pub fn add(&mut self, other: &ToolStatistics) {
        for (time, more) in self.state_time.iter_mut().zip(other.state_time) {
            *time += more;
        }
        self.lots += other.lots;
        self.wafers += other.wafers;
        self.jobs += other.jobs;
        self.setups += other.setups;
        self.maintenances += other.maintenances;
        self.breakdowns += other.breakdowns;
    }

    /// The counts since `start`, an earlier state of the same statistics.
    pub fn since(&self, start: &ToolStatistics) -> ToolStatistics {
        ToolStatistics {
            state_time: std::array::from_fn(|i| self.state_time[i] - start.state_time[i]),
            lots: self.lots - start.lots,
            wafers: self.wafers - start.wafers,
            jobs: self.jobs - start.jobs,
            setups: self.setups - start.setups,
            maintenances: self.maintenances - start.maintenances,
            breakdowns: self.breakdowns - start.breakdowns,
        }
    }
}

/// One tool of a tool group.
///
/// A job is set up (if the tool's setup differs or the step always sets up),
/// loaded, processed and unloaded. Processing follows one rule for all tools:
/// the units of a job (the wafers of a per-wafer step, else the job itself)
/// pass two stages, an entry stage of `interval` and the rest of the process
/// time. A unit enters when the previous one moved on, and moves on when the
/// next stage is free, so a cascading tool (`STNCAP` 2) overlaps consecutive
/// lots; without an interval the entry stage is the whole process time. An
/// interval longer than the process time makes the rest negative: units then
/// start `interval` apart and finish the process time after they start.
///
/// A tool holds at most `STNCAP` jobs and loads one at a time: it offers
/// itself when it has room and every job on it has started processing.
///
/// Breakdowns follow calendars of their own and interrupt everything on the
/// tool, which resumes after the repair. A due preventive maintenance stops
/// new jobs and starts once the tool is empty.
pub(crate) struct Equipment {
    data: Arc<FabData>,
    group: usize,
    tool: u32,
    capacity: usize,
    now: SimTime,
    work: Random,
    failures: Random,
    maintenance_durations: Random,
    setup: Option<SetupId>,
    run: u32,
    jobs: VecDeque<Assigned>,
    /// When the entry stage is free for the next job, and when the last job finishes.
    entry_free: SimTime,
    last_finish: SimTime,
    breakdowns: Vec<Breakdown>,
    /// The tool is down before this time.
    down_until: SimTime,
    maintenances: Vec<Maintenance>,
    /// Maintenances due, waiting for the tool to empty.
    maintenance_due: VecDeque<Distribution>,
    /// A maintenance is in progress before this time.
    maintenance_until: SimTime,
    /// The offer the tool group holds, if any.
    offer: Option<Offer>,
    outputs: Vec<(Port, FabMessage)>,
    state: ToolState,
    statistics: ToolStatistics,
}

/// A job on the tool with the times its phases end.
struct Assigned {
    job: Job,
    setup_end: SimTime,
    load_end: SimTime,
    start: SimTime,
    finish: SimTime,
    unload_end: SimTime,
}

impl Assigned {
    fn state(&self, now: SimTime) -> ToolState {
        if now < self.setup_end {
            ToolState::Setup
        } else if now < self.load_end {
            ToolState::Load
        } else if now < self.finish {
            // Loaded and waiting for the entry stage, which only happens
            // while the previous job processes, or processing.
            ToolState::Process
        } else {
            ToolState::Unload
        }
    }

    fn times(&self) -> [SimTime; 5] {
        [self.setup_end, self.load_end, self.start, self.finish, self.unload_end]
    }

    fn times_mut(&mut self) -> [&mut SimTime; 5] {
        [&mut self.setup_end, &mut self.load_end, &mut self.start, &mut self.finish, &mut self.unload_end]
    }
}

struct Breakdown {
    time_to_failure: Distribution,
    repair: Distribution,
    next: SimTime,
}

struct Maintenance {
    every: Interval,
    duration: Distribution,
    next: Interval,
}

impl Equipment {
    pub fn new(data: Arc<FabData>, group: usize, tool: usize, seed: u64) -> Self {
        let spec = &data.dataset.tool_groups[group];
        let mut failures = Random::new(seed, streams::equipment(group, tool, streams::FAILURES));
        let (mut breakdowns, mut maintenances) = (Vec::new(), Vec::new());
        for downtime in &spec.downtimes {
            match *downtime {
                DowntimeKind::Breakdown { first, time_to_failure, repair } => {
                    breakdowns.push(Breakdown { time_to_failure, repair, next: failures.sample(first) });
                }
                // The first maintenances of the tools are spread evenly:
                // tool i of n is first due at i/n of the first interval.
                DowntimeKind::Maintenance { first, every, duration } => {
                    let (position, tools) = (tool as u64 + 1, spec.tools.len() as u64);
                    let next = match first {
                        Interval::SimTime(first) => {
                            Interval::SimTime(SimTime::from_milliseconds(first.as_milliseconds() * position as i64 / tools as i64))
                        }
                        Interval::Wafers(first) => Interval::Wafers(first * position / tools),
                    };
                    maintenances.push(Maintenance { every, duration, next });
                }
            }
        }
        let mut equipment = Equipment {
            capacity: spec.capacity as usize,
            group,
            tool: tool as u32,
            now: SimTime::ZERO,
            work: Random::new(seed, streams::equipment(group, tool, streams::WORK)),
            failures,
            maintenance_durations: Random::new(seed, streams::equipment(group, tool, streams::MAINTENANCE)),
            setup: None,
            run: 0,
            jobs: VecDeque::new(),
            entry_free: SimTime::ZERO,
            last_finish: SimTime::ZERO,
            breakdowns,
            down_until: SimTime::ZERO,
            maintenances,
            maintenance_due: VecDeque::new(),
            maintenance_until: SimTime::ZERO,
            offer: None,
            outputs: Vec::new(),
            state: ToolState::Idle,
            statistics: ToolStatistics::default(),
            data,
        };
        equipment.settle();
        equipment
    }

    /// The statistics as of `now`, with the time in the current state included.
    pub fn statistics_at(&self, now: SimTime) -> ToolStatistics {
        let mut statistics = self.statistics.clone();
        statistics.state_time[self.state as usize] += now - self.now;
        statistics
    }

    fn is_down(&self) -> bool {
        self.now < self.down_until
    }

    fn in_maintenance(&self) -> bool {
        self.now < self.maintenance_until
    }

    fn wants_offer(&self) -> bool {
        !self.is_down()
            && !self.in_maintenance()
            && self.maintenance_due.is_empty()
            && self.jobs.len() < self.capacity
            && self.jobs.iter().all(|assigned| self.now >= assigned.start)
    }

    /// Accounts the time since the last transition to the state the tool was in.
    fn advance(&mut self, now: SimTime) {
        let spent = &mut self.statistics.state_time[self.state as usize];
        *spent += now - self.now;
        self.now = now;
    }

    /// Completes a transition: closes the critical queue time segments of
    /// the lots that started processing, starts a due maintenance on an empty
    /// tool, updates the state and offers or withdraws the tool.
    fn settle(&mut self) {
        self.close_queue_times();
        if !self.is_down()
            && !self.in_maintenance()
            && self.jobs.is_empty()
            && let Some(duration) = self.maintenance_due.pop_front()
        {
            self.maintenance_until = self.now + self.maintenance_durations.sample(duration);
            self.statistics.maintenances += 1;
        }
        let state = if self.is_down() {
            ToolState::Down
        } else if self.in_maintenance() {
            ToolState::Maintenance
        } else {
            self.jobs.iter().map(|assigned| assigned.state(self.now)).min().unwrap_or(ToolState::Idle)
        };
        self.state = state;
        let offer =
            self.wants_offer().then_some(Offer { setup: self.setup, run: self.run, idle: self.jobs.is_empty() });
        if offer != self.offer {
            let tool = self.tool;
            let message = match offer {
                Some(offer) => FabMessage::Offer { tool, offer },
                None => FabMessage::Withdraw { tool },
            };
            self.outputs.push((STATUS, message));
            self.offer = offer;
        }
    }

    /// Plans the phases of a job assigned now.
    fn assign(&mut self, job: Job) {
        let data = self.data.clone();
        let spec = &data.dataset.tool_groups[self.group];
        let step = data.step(job.first());
        let begin = self.now.max(self.down_until).max(self.maintenance_until);
        let lots = job.lots().len() as u32;
        let setup_time = match data.setup_time(self.setup, step) {
            Some(duration) => {
                self.setup = step.setup.as_ref().map(|setup| setup.setup);
                self.run = 0;
                self.statistics.setups += 1;
                self.work.sample(duration)
            }
            None => SimTime::ZERO,
        };
        self.run += lots;
        let process_time = self.work.sample(step.process_time);
        let interval = step.interval.unwrap_or(process_time);
        let rest = process_time - interval;
        let spacing = interval.max(rest);
        let units = match step.unit {
            ProcessUnit::Wafer => i64::from(job.first().wafers),
            ProcessUnit::Lot | ProcessUnit::Batch => 1,
        };
        let setup_end = begin + setup_time;
        let load_end = setup_end + spec.load;
        let start = load_end.max(self.entry_free);
        let first_moved = (start + interval).max(self.last_finish);
        self.entry_free = first_moved + times(spacing, units - 1);
        self.last_finish = self.entry_free + rest;
        let unload_end = self.last_finish + spec.unload;
        self.jobs.push_back(Assigned { job, setup_end, load_end, start, finish: self.last_finish, unload_end });
    }

    /// A lot's critical queue time segment closes when the lot starts
    /// processing at the segment's exit step.
    fn close_queue_times(&mut self) {
        let now = self.now;
        for assigned in self.jobs.iter_mut().filter(|assigned| assigned.start <= now) {
            for lot in assigned.job.lots_mut() {
                if let Some(window) = lot.queue_time.filter(|window| window.until == lot.step) {
                    let closed = Record::QueueTimeClosed { product: lot.product, window, started: assigned.start };
                    self.outputs.push((RECORD, FabMessage::Record(closed)));
                    lot.queue_time = None;
                }
            }
        }
    }

    /// The job at the front leaves after unloading; its lots carry where and
    /// when they were processed.
    fn depart(&mut self) {
        let Assigned { job, start, finish, .. } = self.jobs.pop_front().expect("a job to depart");
        let processing = Processing { tool: self.tool, start, finish };
        let mut send = |mut lot: Lot| {
            lot.processing = processing;
            self.statistics.lots += 1;
            self.statistics.wafers += u64::from(lot.wafers);
            self.outputs.push((DONE, FabMessage::Lot(lot)));
        };
        match job {
            Job::Lot(lot) => send(lot),
            Job::Batch(lots) => lots.into_iter().for_each(send),
        }
        self.statistics.jobs += 1;
    }

    /// Queues the maintenances whose next due point, in time or processed
    /// wafers, has been reached.
    fn queue_due_maintenances(&mut self) {
        let (now, wafers) = (self.now, self.statistics.wafers);
        for maintenance in &mut self.maintenances {
            loop {
                maintenance.next = match (maintenance.next, maintenance.every) {
                    (Interval::SimTime(next), Interval::SimTime(every)) if next <= now => Interval::SimTime(next + every),
                    (Interval::Wafers(next), Interval::Wafers(every)) if next <= wafers => {
                        Interval::Wafers(next + every)
                    }
                    _ => break,
                };
                self.maintenance_due.push_back(maintenance.duration);
            }
        }
    }

    /// A breakdown now: everything on the tool is interrupted until the
    /// repair ends. Downtimes of several calendars overlap in calendar time.
    fn fail(&mut self, breakdown: usize) {
        let now = self.now;
        let repair = self.failures.sample(self.breakdowns[breakdown].repair);
        let next = now + repair + self.failures.sample(self.breakdowns[breakdown].time_to_failure);
        self.breakdowns[breakdown].next = next;
        self.statistics.breakdowns += 1;
        let resume = self.down_until.max(now);
        let extension = (now + repair) - resume;
        if extension > SimTime::ZERO {
            let pending = self.jobs.iter_mut().flat_map(Assigned::times_mut);
            let tool = [&mut self.entry_free, &mut self.last_finish, &mut self.maintenance_until];
            for time in pending.chain(tool) {
                if *time > now {
                    *time += extension;
                }
            }
            self.down_until = now + repair;
        }
    }

    /// The earliest time something happens on the tool: a departure,
    /// breakdown or maintenance due at or before `now` is due now. `None`
    /// if nothing will happen without a new job.
    fn next_event(&self) -> Option<SimTime> {
        if !self.outputs.is_empty() {
            return Some(self.now);
        }
        let ends = self.jobs.iter().flat_map(Assigned::times);
        let ends = ends.chain([self.down_until, self.maintenance_until]).filter(|&time| time > self.now);
        let departure = self.jobs.front().map(|assigned| assigned.unload_end);
        let failures = self.breakdowns.iter().map(|breakdown| breakdown.next);
        let maintenances = self.maintenances.iter().filter_map(|maintenance| match maintenance.next {
            Interval::SimTime(next) => Some(next),
            Interval::Wafers(_) => None,
        });
        let next = ends.chain(departure).chain(failures).chain(maintenances).min();
        next.map(|next| next.max(self.now))
    }
}

impl Atomic<FabMessage> for Equipment {
    fn time_advance(&self) -> Option<SimTime> {
        self.next_event().map(|next| next - self.now)
    }

    fn output(&self, outbox: &mut Outbox<FabMessage>) {
        for (port, message) in &self.outputs {
            outbox.send(*port, message.clone());
        }
    }

    fn internal_transition(&mut self, now: SimTime) {
        self.advance(now);
        // The outputs were sent at this instant.
        self.outputs.clear();
        while self.jobs.front().is_some_and(|assigned| assigned.unload_end <= now) {
            self.depart();
        }
        self.queue_due_maintenances();
        for breakdown in 0..self.breakdowns.len() {
            if self.breakdowns[breakdown].next <= now {
                self.fail(breakdown);
            }
        }
        self.settle();
    }

    fn external_transition(&mut self, now: SimTime, _elapsed: SimTime, _port: Port, message: FabMessage) {
        self.advance(now);
        let FabMessage::Job(job) = message else { unreachable!("tools receive jobs only") };
        // The tool group consumed the offer with this job.
        self.offer = None;
        self.assign(job);
        self.settle();
    }
}
