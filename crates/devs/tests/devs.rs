//! Generator-Processor-Transducer, the textbook DEVS example (Zeigler et al.), built
//! hierarchically, plus the engine-specific behaviour: events due at the same time run in the order
//! they were scheduled, a moved event fires only at its new time, and the observer sees the engine's
//! report times.

use des_engine::{MListEventList, SimTime};
use devs::{Atomic, Coupled, Network, Observer, Outbox, Port, Simulator};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Job(u32),
    Stop,
}

const OUT: Port = 0;
const IN: Port = 0;
const IN_SOLVED: Port = 1;
const IN_STOP: Port = 2;

fn ms(value: i64) -> SimTime {
    SimTime::from_milliseconds(value)
}

/// Emits job `n` every `period` until stopped or `last` was sent.
struct Generator {
    period: SimTime,
    next_job: u32,
    last: u32,
    stopped: bool,
}

impl Generator {
    fn new(period: i64, last: u32) -> Self {
        Self {
            period: ms(period),
            next_job: 1,
            last,
            stopped: false,
        }
    }
}

impl Atomic<Msg> for Generator {
    fn time_advance(&self) -> Option<SimTime> {
        (!self.stopped && self.next_job <= self.last).then_some(self.period)
    }
    fn output(&self, outbox: &mut Outbox<Msg>) {
        outbox.send(OUT, Msg::Job(self.next_job));
    }
    fn internal_transition(&mut self, _now: SimTime) {
        self.next_job += 1;
    }
    fn external_transition(&mut self, _now: SimTime, _elapsed: SimTime, _port: Port, _msg: Msg) {
        self.stopped = true;
    }
}

/// Serves one job at a time for `service`; jobs arriving while busy are lost.
struct Processor {
    service: SimTime,
    job: Option<(u32, SimTime)>,
    now: SimTime,
}

impl Atomic<Msg> for Processor {
    fn time_advance(&self) -> Option<SimTime> {
        self.job.map(|(_, done)| done - self.now)
    }
    fn output(&self, outbox: &mut Outbox<Msg>) {
        if let Some((job, _)) = self.job {
            outbox.send(OUT, Msg::Job(job));
        }
    }
    fn internal_transition(&mut self, now: SimTime) {
        self.now = now;
        self.job = None;
    }
    fn external_transition(&mut self, now: SimTime, _elapsed: SimTime, _port: Port, msg: Msg) {
        self.now = now;
        if let (None, Msg::Job(job)) = (self.job, msg) {
            self.job = Some((job, now + self.service));
        }
    }
}

/// Logs arrivals and completions, and stops the generator at `end`.
struct Transducer {
    end: SimTime,
    now: SimTime,
    arrived: Vec<(u32, SimTime)>,
    solved: Vec<(u32, SimTime)>,
    stop_sent: bool,
}

impl Transducer {
    fn new(end: i64) -> Self {
        Self {
            end: ms(end),
            now: SimTime::ZERO,
            arrived: Vec::new(),
            solved: Vec::new(),
            stop_sent: false,
        }
    }
}

impl Atomic<Msg> for Transducer {
    fn time_advance(&self) -> Option<SimTime> {
        (!self.stop_sent).then(|| self.end - self.now)
    }
    fn output(&self, outbox: &mut Outbox<Msg>) {
        outbox.send(OUT, Msg::Stop);
    }
    fn internal_transition(&mut self, now: SimTime) {
        self.now = now;
        self.stop_sent = true;
    }
    fn external_transition(&mut self, now: SimTime, _elapsed: SimTime, port: Port, msg: Msg) {
        self.now = now;
        if let Msg::Job(job) = msg {
            let log = if port == IN {
                &mut self.arrived
            } else {
                &mut self.solved
            };
            log.push((job, now));
        }
    }
}

/// Fires `delay` after the last input it received: every input moves its event.
struct Timeout {
    delay: SimTime,
    now: SimTime,
    due: Option<SimTime>,
    fired: Vec<SimTime>,
}

impl Atomic<Msg> for Timeout {
    fn time_advance(&self) -> Option<SimTime> {
        self.due.map(|due| due - self.now)
    }
    fn output(&self, _outbox: &mut Outbox<Msg>) {}
    fn internal_transition(&mut self, now: SimTime) {
        self.now = now;
        self.due = None;
        self.fired.push(now);
    }
    fn external_transition(&mut self, now: SimTime, _elapsed: SimTime, _port: Port, _msg: Msg) {
        self.now = now;
        self.due = Some(now + self.delay);
    }
}

/// Records the report times and how many jobs the transducer had seen by then.
#[derive(Default)]
struct Reports {
    warm_up: Option<(SimTime, usize)>,
    weeks: Vec<(SimTime, usize)>,
}

fn arrived(network: &Network<Msg>) -> usize {
    network.models::<Transducer>().next().unwrap().arrived.len()
}

impl Observer<Msg> for Reports {
    fn warm_up_ended(&mut self, now: SimTime, network: &Network<Msg>) {
        self.warm_up = Some((now, arrived(network)));
    }
    fn week_passed(&mut self, now: SimTime, network: &Network<Msg>) {
        self.weeks.push((now, arrived(network)));
    }
}

fn gpt(period: i64, service: i64, end: i64) -> Coupled<Msg> {
    let mut frame = Coupled::new();
    let generator = frame.add_atomic(Generator::new(period, u32::MAX));
    let transducer = frame.add_atomic(Transducer::new(end));
    frame.couple(generator, OUT, transducer, IN);
    frame.couple(transducer, OUT, generator, IN_STOP);
    frame.couple_output(generator, OUT, OUT);
    frame.couple_input(IN_SOLVED, transducer, IN_SOLVED);

    let mut root = Coupled::new();
    let frame = root.add_coupled(frame);
    let processor = root.add_atomic(Processor {
        service: ms(service),
        job: None,
        now: SimTime::ZERO,
    });
    root.couple(frame, OUT, processor, IN);
    root.couple(processor, OUT, frame, IN_SOLVED);
    root
}

fn run(root: Coupled<Msg>, end: SimTime, warm_up: SimTime) -> devs::Finished<Msg, Reports> {
    Simulator::new(root, MListEventList::new(), Reports::default()).run(end, warm_up)
}

#[test]
fn gpt_matches_hand_computed_trajectory() {
    let finished = run(gpt(10, 15, 100), SimTime::from_seconds(1), SimTime::ZERO);
    let network = finished.network();
    let transducer = network.models::<Transducer>().next().unwrap();
    // Jobs 1..=9 are generated at 10, 20, ..., 90. At t = 100 the transducer's event, scheduled at
    // time zero, runs before the generator's, scheduled at t = 90: the stop takes job 10 back.
    let arrived: Vec<u32> = transducer.arrived.iter().map(|(job, _)| *job).collect();
    assert_eq!(arrived, (1..=9).collect::<Vec<_>>());
    // The processor accepts every other job and finishes it 15 ms later.
    assert_eq!(
        transducer.solved,
        vec![(1, ms(25)), (3, ms(45)), (5, ms(65)), (7, ms(85)), (9, ms(105))]
    );
}

/// A receiver whose own event is due exactly when an input arrives keeps that event: it stores the
/// absolute due time and derives `ta` from it.
#[test]
fn input_at_an_imminent_receiver_keeps_its_internal_event() {
    let mut root = Coupled::new();
    let generator = root.add_atomic(Generator::new(10, u32::MAX));
    let processor = root.add_atomic(Processor {
        service: ms(10),
        job: Some((0, ms(10))),
        now: SimTime::ZERO,
    });
    let transducer = root.add_atomic(Transducer::new(15));
    root.couple(generator, OUT, processor, IN);
    root.couple(processor, OUT, transducer, IN_SOLVED);
    root.couple(transducer, OUT, generator, IN_STOP);

    let finished = run(root, SimTime::from_seconds(1), SimTime::ZERO);
    // At t = 10 job 1 reaches the busy processor (lost), then job 0 completes.
    let network = finished.network();
    let solved = &network.models::<Transducer>().next().unwrap().solved;
    assert_eq!(solved, &vec![(0, ms(10))]);
}

#[test]
fn a_moved_event_fires_only_at_its_new_time() {
    let mut root = Coupled::new();
    let generator = root.add_atomic(Generator::new(3, 10));
    let timeout = root.add_atomic(Timeout {
        delay: ms(10),
        now: SimTime::ZERO,
        due: None,
        fired: Vec::new(),
    });
    root.couple(generator, OUT, timeout, IN);

    let finished = run(root, SimTime::from_seconds(1), SimTime::ZERO);
    let network = finished.network();
    // Inputs at 3, 6, ..., 30 each move the timeout; it fires once, 10 ms after the last.
    assert_eq!(network.models::<Timeout>().next().unwrap().fired, vec![ms(40)]);
    // 10 internal transitions of the generator, 10 inputs and 1 internal transition of the timeout.
    assert_eq!(network.transitions(), 21);
}

#[test]
fn the_observer_sees_the_end_of_the_warm_up_and_every_week_after_it() {
    let hour = 3_600_000;
    let day = SimTime::from_days(1);
    let finished = run(gpt(hour, hour / 2, 30 * 24 * hour), SimTime::from_days(21), day);
    let reports = finished.observer();
    // The report events were scheduled before the generator's event at the same time.
    assert_eq!(reports.warm_up, Some((day, 23)));
    assert_eq!(
        reports.weeks,
        vec![
            (SimTime::from_days(8), 8 * 24 - 1),
            (SimTime::from_days(15), 15 * 24 - 1)
        ]
    );
}

#[test]
fn without_a_warm_up_statistics_count_from_the_start() {
    let hour = 3_600_000;
    let finished = run(
        gpt(hour, hour / 2, 30 * 24 * hour),
        SimTime::from_days(14),
        SimTime::ZERO,
    );
    let reports = finished.observer();
    assert_eq!(reports.warm_up, None);
    assert_eq!(
        reports.weeks,
        vec![
            (SimTime::from_days(7), 7 * 24 - 1),
            (SimTime::from_days(14), 14 * 24 - 1)
        ]
    );
}
