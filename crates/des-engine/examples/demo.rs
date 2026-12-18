//! Port of SharpSim's demo: a source creates a job every 5 s and hands it to an idle machine, which
//! works on it for 10 s, or queues it until one becomes idle.
//!
//! `cargo run -p des-engine --example demo`

use std::collections::VecDeque;
use std::rc::Rc;

use des_engine::{
    Action, Event, EventList, History, NodeRef, SimNode, SimNodeBase, SimObject, SimTime,
    Simulation,
};

#[derive(Default)]
struct DemoHistory {
    total_waiting_time_in_queue: f64,
    total_processed_jobs: u32,
    total_processing_time: f64,
    total_idle_time: f64,
}

impl History for DemoHistory {
    fn initialize_report(&mut self, now: SimTime) {
        println!("Simulation starts at {now}");
    }

    fn report_weekly(&mut self, now: SimTime) {
        println!("Weekly report at {now}");
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum MachineState {
    Idle,
    Processing,
}

struct Machine {
    base: SimNodeBase<MachineState, ()>,
    processing_job_id: Option<u32>,
}

impl Machine {
    fn new(id: i32, name: &str) -> Self {
        Self {
            base: SimNodeBase::new(id, name),
            processing_job_id: None,
        }
    }

    fn is_idle(&self) -> bool {
        self.base.state() == Some(&MachineState::Idle)
    }

    fn processing_time(&self) -> SimTime {
        SimTime::from_seconds(10)
    }

    /// Books the time spent in the state being left, then enters `new_state`.
    fn set_state(&mut self, sim: &mut Simulation<DemoHistory>, new_state: MachineState) {
        let now = sim.now();
        if let Some(&state) = self.base.state() {
            let seconds = (now - self.base.last_state_updated_time()).total_seconds();
            let history = sim.history_mut();
            match state {
                MachineState::Idle => history.total_idle_time += seconds,
                MachineState::Processing => history.total_processing_time += seconds,
            }
        }
        self.base.set_state(now, new_state);
    }
}

impl SimObject for Machine {
    fn id(&self) -> i32 {
        self.base.id()
    }

    fn name(&self) -> &str {
        self.base.name()
    }
}

impl SimNode<DemoHistory> for Machine {
    fn initialize(this: &NodeRef<Self>, sim: &mut Simulation<DemoHistory>) {
        let mut machine = this.borrow_mut();
        machine.base.initialize();
        machine.processing_job_id = None;
        println!("{} initialized.", machine.describe());
        machine.set_state(sim, MachineState::Idle);
    }
}

/// A machine, already reserved for the job, starts it; `callbacks` run when it finishes.
struct ProcessJob {
    time: SimTime,
    machine: NodeRef<Machine>,
    job_id: u32,
    callbacks: Vec<Action<DemoHistory>>,
}

impl Event<DemoHistory> for ProcessJob {
    fn time(&self) -> SimTime {
        self.time
    }

    fn execute(self: Box<Self>, sim: &mut Simulation<DemoHistory>) {
        let processing_time = {
            let mut machine = self.machine.borrow_mut();
            println!("{:<7} : {} starts job {}", sim.now(), machine.name(), self.job_id);
            machine.processing_job_id = Some(self.job_id);
            machine.processing_time()
        };
        sim.delay(
            processing_time,
            vec![Box::new(move |sim| self.process_finished(sim))],
        );
    }
}

impl ProcessJob {
    fn process_finished(self, sim: &mut Simulation<DemoHistory>) {
        {
            let mut machine = self.machine.borrow_mut();
            println!("{:<7} : {} finishes job {}", sim.now(), machine.name(), self.job_id);
            machine.processing_job_id = None;
            machine.set_state(sim, MachineState::Idle);
        }
        sim.history_mut().total_processed_jobs += 1;
        for callback in self.callbacks {
            callback(sim);
        }
    }
}

struct Source {
    base: SimNodeBase<(), ()>,
    last_job_id: u32,
    machines: Vec<NodeRef<Machine>>,
    /// Waiting jobs with the time they joined the queue.
    job_queue: VecDeque<(u32, SimTime)>,
}

impl Source {
    fn new(id: i32, name: &str, machines: Vec<NodeRef<Machine>>) -> Self {
        Self {
            base: SimNodeBase::new(id, name),
            last_job_id: 0,
            machines,
            job_queue: VecDeque::new(),
        }
    }

    fn idle_machine(&self) -> Option<NodeRef<Machine>> {
        self.machines
            .iter()
            .find(|machine| machine.borrow().is_idle())
            .cloned()
    }
}

impl SimObject for Source {
    fn id(&self) -> i32 {
        self.base.id()
    }

    fn name(&self) -> &str {
        self.base.name()
    }
}

impl SimNode<DemoHistory> for Source {
    fn initialize(this: &NodeRef<Self>, sim: &mut Simulation<DemoHistory>) {
        let mut source = this.borrow_mut();
        source.base.initialize();
        source.last_job_id = 0;
        source.job_queue.clear();
        println!("{} initialized.", source.describe());
        sim.schedule(GenerateJob {
            time: sim.now(),
            source: Rc::clone(this),
        });
    }
}

/// The source creates a job and schedules the next one.
struct GenerateJob {
    time: SimTime,
    source: NodeRef<Source>,
}

impl Event<DemoHistory> for GenerateJob {
    fn time(&self) -> SimTime {
        self.time
    }

    fn execute(self: Box<Self>, sim: &mut Simulation<DemoHistory>) {
        sim.schedule(GenerateJob {
            time: self.time + SimTime::from_seconds(5),
            source: Rc::clone(&self.source),
        });

        let mut source = self.source.borrow_mut();
        source.last_job_id += 1;
        let job_id = source.last_job_id;
        println!("{:<7} : {} generates job {job_id}", sim.now(), source.name());

        match source.idle_machine() {
            Some(machine) => assign(sim, &self.source, source.name(), machine, job_id),
            None => {
                println!("{:<7} : {} queues job {job_id}", sim.now(), source.name());
                source.job_queue.push_back((job_id, sim.now()));
            }
        }
    }
}

/// Reserves `machine` for the job at once, so no other job is given to it at the same time, and
/// schedules the start.
fn assign(
    sim: &mut Simulation<DemoHistory>,
    source: &NodeRef<Source>,
    source_name: &str,
    machine: NodeRef<Machine>,
    job_id: u32,
) {
    println!("{:<7} : {source_name} assigns job {job_id} to {}", sim.now(), machine.borrow().name());
    machine.borrow_mut().set_state(sim, MachineState::Processing);
    sim.schedule(ProcessJob {
        time: sim.now(),
        machine,
        job_id,
        callbacks: vec![assign_next_job(Rc::clone(source))],
    });
}

/// When a machine finishes, gives it the job that has waited longest.
fn assign_next_job(source: NodeRef<Source>) -> Action<DemoHistory> {
    Box::new(move |sim| {
        let mut waiting = source.borrow_mut();
        let Some(machine) = waiting.idle_machine() else {
            return;
        };
        let Some((job_id, queued_at)) = waiting.job_queue.pop_front() else {
            return;
        };
        sim.history_mut().total_waiting_time_in_queue += (sim.now() - queued_at).total_seconds();
        assign(sim, &source, waiting.name(), machine, job_id);
    })
}

fn main() {
    let mut sim = Simulation::new(EventList::new(), DemoHistory::default());
    let machine = sim.add_node(Machine::new(1, "Machine1"));
    sim.add_node(Source::new(2, "Source1", vec![machine]));

    sim.run(60);

    let history = sim.history();
    println!();
    println!("Processed jobs        : {}", history.total_processed_jobs);
    println!("Waiting time in queue : {} s", history.total_waiting_time_in_queue);
    println!("Processing time       : {} s", history.total_processing_time);
    println!("Idle time             : {} s", history.total_idle_time);
}
