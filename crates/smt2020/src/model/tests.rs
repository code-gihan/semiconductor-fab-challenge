//! Mechanism tests on small hand-computable fabs, written as AutoSched text
//! models (cells separated by commas here).

use std::collections::HashMap;
use std::sync::Arc;

use des_engine::{EventList, SimTime};
use devs::{Finished, Network, Observer, Simulator};

use super::dispatch::{Offer, Selection, Selector, Waiting};
use super::equipment::{ToolState, ToolStatistics};
use super::*;
use crate::dataset::StepIndex;
use crate::lot::{Lot, QueueTimeWindow};

fn minutes(count: i64) -> SimTime {
    SimTime::from_minutes(count)
}

const OPTIONS: &str = "SIM_START,01/01/18 00:00:00
COMMENT_CHARACTER,~
PRODUCT_FILES,file,part.txt
STATION_FILES,file,tool.txt
ORDER_FILES,file,order.txt
SETUP_FILES,file,setup.txt
SETUPGROUP_FILES,file,setupgrp.txt
FROMTO_FILES,file,fromto.txt
DOWNCAL_FILES,file,downcal.txt
PMCAL_FILES,file,pmcal.txt
ATTACH_FILES,file,attach.txt
SEQ_ADDS_SETUP_DELAYS,N";

const PART: &str = "PARTGRP,PARTFAM,PART,ROUTEFILE,ROUTE
Saleable,f,p,route.txt,r";

const TOOL_HEADER: &str =
    "STNFAM,STN,RULE,FWLRANK,BATCHCRITF,BATCHPER,LTIME,LTUNITS,ULTIME,ULTUNITS,STNCAP,STNQTY,STNGRP,STNFAMLOC,SETUPGRP";

/// A dataset from the given files; files not given are empty tables.
fn model(files: &[(&str, &str)]) -> Dataset {
    let mut contents: HashMap<String, Vec<u8>> = [
        ("options.def", OPTIONS),
        ("part.txt", PART),
        ("order.txt", "LOT,PART,PRIOR,PIECES,START,DUE"),
        ("setup.txt", "CURSETUP,NEWSETUP,STIME,STUNITS"),
        ("setupgrp.txt", "SETUPGRP,SETUP,MINRUN"),
        ("fromto.txt", "FROMLOC,TOLOC,DDIST,DTIME,DTIME2,DUNITS"),
        ("downcal.txt", "DOWNCALNAME,DOWNCALTYPE,MTTFDIST,MTTF,MTTFUNITS,MTTRDIST,MTTR,MTTRUNITS"),
        ("pmcal.txt", "PMCALNAME,PMCALTYPE,MTBPM,MTBPMUNITS,MTTRDIST,MTTR,MTTR2,MTTRUNITS"),
        ("attach.txt", "CALNAME,CALTYPE,RESTYPE,RESNAME,FOADIST,FOA,FOAUNITS"),
    ]
    .into_iter()
    .chain(files.iter().copied())
    .map(|(name, text)| (name.to_owned(), text.replace(',', "\t").into_bytes()))
    .collect();
    contents.entry("tool.txt".to_owned()).or_default();
    Dataset::from_files("test", &contents).expect("test model loads")
}

/// Single lots released at the given minute of the first day, due a day later.
fn orders(releases: &[(&str, &str, i64)]) -> String {
    let mut text = String::from("LOT,PART,PRIOR,PIECES,START,DUE");
    for (lot, part, minute) in releases {
        let start = format!("01/01/18 {:02}:{:02}:00", minute / 60, minute % 60);
        text.push_str(&format!("\n{lot},{part},10,25,{start},01/02/18 00:00:00"));
    }
    text
}

/// Observes nothing: the tests look at the models after the run.
struct Unobserved;

impl Observer<FabMessage> for Unobserved {
    fn warm_up_ended(&mut self, _now: SimTime, _network: &Network<FabMessage>) {}
    fn week_passed(&mut self, _now: SimTime, _network: &Network<FabMessage>) {}
}

type Run = Finished<FabMessage, Unobserved>;

fn simulate(dataset: &Dataset, until: SimTime) -> Run {
    simulate_by(dataset, None, until)
}

fn simulate_by(dataset: &Dataset, strategy: Option<&Strategy>, until: SimTime) -> Run {
    let data = Arc::new(FabData::new(dataset, None, strategy, None));
    Simulator::new(fab(&data, 7), EventList::new(), Unobserved).run(until, SimTime::ZERO)
}

fn transducer(network: &Network<FabMessage>) -> &Transducer {
    network.models::<Transducer>().next().expect("a transducer")
}

fn tools(run: &Run) -> Vec<ToolStatistics> {
    run.network().models::<Equipment>().map(|tool| tool.statistics_at(run.end())).collect()
}

fn time_in(statistics: &ToolStatistics, state: ToolState) -> SimTime {
    statistics.state_time[state as usize]
}

fn completed(transducer: &Transducer) -> u64 {
    transducer.lots.values().map(|lots| lots.completed).sum()
}

fn completed_cycle_time(transducer: &Transducer) -> SimTime {
    SimTime::from_milliseconds(transducer.lots.values().map(|lots| lots.cycle_time).sum::<i128>() as i64)
}

#[test]
fn cascading_tool_overlaps_consecutive_lots() {
    // Per wafer 10 min, a new wafer every 6 min: wafers follow each other
    // every max(6, 10 - 6) = 6 min. Lot A loads at 0-1, its first wafer moves
    // on at 7, its last at 7 + 24·6 = 151 and finishes at 155, unloaded at
    // 156. Lot B loads at 1-2 while A processes, enters at 151 and its first
    // wafer moves on at max(157, 155) = 157; it finishes at 157 + 144 + 4 =
    // 305 and is unloaded at 306.
    let dataset = model(&[
        ("tool.txt", &format!("{TOOL_HEADER}\nC,C,rule_HotLotFIRST,rank_FIFO,,,1,min,1,min,2,1,A,Fab,")),
        ("route.txt", "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,PartInterval,PartIntUnits\nr,1,C,10,min,per_piece,6,min"),
        ("order.txt", &orders(&[("A", "p", 0), ("B", "p", 0)])),
    ]);
    let simulator = simulate(&dataset, minutes(400));
    let network = simulator.network();
    let transducer = transducer(&network);
    assert_eq!(completed(transducer), 2);
    assert_eq!(completed_cycle_time(transducer), minutes(156 + 306));
    let tool = &tools(&simulator)[0];
    // B's loading and A's unloading overlap processing.
    assert_eq!(time_in(tool, ToolState::Load), minutes(1));
    assert_eq!(time_in(tool, ToolState::Process), minutes(304));
    assert_eq!(time_in(tool, ToolState::Unload), minutes(1));
    assert_eq!(time_in(tool, ToolState::Idle), minutes(94));
}

#[test]
fn idle_tools_choose_again_when_a_lot_arrives_under_a_hold() {
    // Two tools, 60 min a lot, and lots start only after waiting an hour. A
    // and B arrive at 0 and are held. When C arrives at 90, both idle tools
    // choose again and take A and B; C, held, starts when a tool offers at
    // 150 and finishes at 210.
    let dataset = model(&[
        ("tool.txt", &format!("{TOOL_HEADER}\nG,G,rule_HotLotFIRST,rank_FIFO,,,,,,,,2,A,Fab,")),
        ("route.txt", "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER\nr,1,G,60,min,per_lot"),
        ("order.txt", &orders(&[("A", "p", 0), ("B", "p", 0), ("C", "p", 90)])),
    ]);
    let json = r#"{ "nodes": [{ "id": "early", "formula": "waiting_hours < 1" }], "keys": [], "hold": "early" }"#;
    let run = simulate_by(&dataset, Some(&Strategy::from_json(json).unwrap()), minutes(400));
    let network = run.network();
    let transducer = transducer(&network);
    assert_eq!(completed(transducer), 3);
    assert_eq!(completed_cycle_time(transducer), minutes(150 + 150 + 120));
}

#[test]
fn cascading_tool_chooses_only_when_it_offers() {
    // As above, but B arrives at 30, after the tool's offer at 1 found no
    // lot. The busy tool is not woken (VALIDATION.md, cascading tools):
    // B waits until A leaves at 156, loads at 156-157, its first wafer moves
    // on at 163, and it finishes at 163 + 144 + 4 = 311, unloaded at 312.
    let dataset = model(&[
        ("tool.txt", &format!("{TOOL_HEADER}\nC,C,rule_HotLotFIRST,rank_FIFO,,,1,min,1,min,2,1,A,Fab,")),
        ("route.txt", "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,PartInterval,PartIntUnits\nr,1,C,10,min,per_piece,6,min"),
        ("order.txt", &orders(&[("A", "p", 0), ("B", "p", 30)])),
    ]);
    let simulator = simulate(&dataset, minutes(400));
    let network = simulator.network();
    let transducer = transducer(&network);
    assert_eq!(completed(transducer), 2);
    assert_eq!(completed_cycle_time(transducer), minutes(156 + (312 - 30)));
}

#[test]
fn cascade_interval_longer_than_the_process_time_spaces_the_wafers() {
    // Per wafer 4 min, a new wafer every 6 min: wafers start 6 min apart and
    // finish 4 min after they start. Lot A loads at 0-1, its wafers start at
    // 1, 7, ..., 145, the last finishes at 149, unloaded at 150. Lot B loads
    // at 1-2, its first wafer starts 6 min after A's last one, at 151, its
    // last at 295; it finishes at 299 and is unloaded at 300.
    let dataset = model(&[
        ("tool.txt", &format!("{TOOL_HEADER}\nC,C,rule_HotLotFIRST,rank_FIFO,,,1,min,1,min,2,1,A,Fab,")),
        ("route.txt", "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,PartInterval,PartIntUnits\nr,1,C,4,min,per_piece,6,min"),
        ("order.txt", &orders(&[("A", "p", 0), ("B", "p", 0)])),
    ]);
    let simulator = simulate(&dataset, minutes(400));
    let network = simulator.network();
    let transducer = transducer(&network);
    assert_eq!(completed(transducer), 2);
    assert_eq!(completed_cycle_time(transducer), minutes(150 + 300));
}

#[test]
fn batches_respect_minimum_and_maximum_size() {
    // 50 to 75 wafers of 25-wafer lots. A and B make a batch at 0 that takes
    // the tool until 102. L1 to L4 arrive meanwhile: the first three make the
    // next batch (102-204), the fourth waits for L5, released at 300 (300-402).
    let dataset = model(&[
        (
            "tool.txt",
            &format!("{TOOL_HEADER}\nB,B,rule_HotLotFIRST,rank_FIFO,crit_sameroutestep,piece,1,min,1,min,,1,A,Fab,"),
        ),
        ("route.txt", "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,BATCHMN,BATCHMX\nr,1,B,100,min,per_batch,50,75"),
        (
            "order.txt",
            &orders(&[("A", "p", 0), ("B", "p", 0), ("L1", "p", 10), ("L2", "p", 20), ("L3", "p", 30), ("L4", "p", 40), ("L5", "p", 300)]),
        ),
    ]);
    let simulator = simulate(&dataset, minutes(500));
    let network = simulator.network();
    let transducer = transducer(&network);
    assert_eq!(completed(transducer), 7);
    let first = 2 * 102;
    let second = (204 - 10) + (204 - 20) + (204 - 30);
    let third = (402 - 40) + (402 - 300);
    assert_eq!(completed_cycle_time(transducer), minutes(first + second + third));
    assert_eq!(tools(&simulator)[0].jobs, 3);
}

#[test]
fn arriving_lot_wakes_the_idle_tool_that_can_form_a_batch() {
    // F batches two lots at step c. E holds tool 1 for 0-100 and D tool 2 for
    // 0-600 at step a, which dedicates D's step c to tool 2, where D then
    // waits alone. Y arrives at c at 700: tool 1, idle the longest, has only Y
    // and forms no batch, so tool 2 is woken and batches D and Y until 760.
    let parts = "PARTGRP,PARTFAM,PART,ROUTEFILE,ROUTE
Saleable,f,p,route.txt,r
Saleable,f,q,route.txt,s
Saleable,f,e,route.txt,t";
    let route = "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,BATCHMN,BATCHMX,SVESTN,FORSTEP
t,x,F,100,min,per_batch,25,25,,
r,a,F,600,min,per_batch,25,25,yes,c
r,c,F,60,min,per_batch,50,100,,
s,c,F,60,min,per_batch,50,100,,";
    let dataset = model(&[
        ("tool.txt", &format!("{TOOL_HEADER}\nF,F,rule_HotLotFIRST,rank_FIFO,crit_samestepname,piece,,,,,,2,A,Fab,")),
        ("part.txt", parts),
        ("route.txt", route),
        ("order.txt", &orders(&[("E", "e", 0), ("D", "p", 0), ("Y", "q", 700)])),
    ]);
    let simulator = simulate(&dataset, minutes(1000));
    let network = simulator.network();
    let transducer = transducer(&network);
    assert_eq!(completed(transducer), 3);
    assert_eq!(completed_cycle_time(transducer), minutes(100 + 760 + 60));
    let jobs: Vec<u64> = tools(&simulator).iter().map(|tool| tool.jobs).collect();
    assert_eq!(jobs, [1, 2]);
}

#[test]
fn breakdown_interrupts_processing_until_repaired() {
    // Processing 1-101 is interrupted by a failure at 10 repaired at 15.
    let dataset = model(&[
        ("tool.txt", &format!("{TOOL_HEADER}\nT,T,rule_HotLotFIRST,rank_FIFO,,,1,min,1,min,,1,A,Fab,")),
        ("route.txt", "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER\nr,1,T,100,min,per_lot"),
        ("order.txt", &orders(&[("A", "p", 0)])),
        (
            "downcal.txt",
            "DOWNCALNAME,DOWNCALTYPE,MTTFDIST,MTTF,MTTFUNITS,MTTRDIST,MTTR,MTTRUNITS\nX,mttf_by_cal,constant,1000,min,constant,5,min",
        ),
        ("attach.txt", "CALNAME,CALTYPE,RESTYPE,RESNAME,FOADIST,FOA,FOAUNITS\nX,down,stnfam,T,constant,10,min"),
    ]);
    let simulator = simulate(&dataset, minutes(200));
    assert_eq!(completed_cycle_time(transducer(&simulator.network())), minutes(107));
    let tool = &tools(&simulator)[0];
    assert_eq!(tool.breakdowns, 1);
    assert_eq!(time_in(tool, ToolState::Down), minutes(5));
    assert_eq!(time_in(tool, ToolState::Process), minutes(100));
}

#[test]
fn first_maintenances_are_spread_over_the_tools() {
    // Every 100 min for 10 min, first after 40 min: tools 1-4 start at 10, 20, 30, 40.
    let dataset = model(&[
        ("tool.txt", &format!("{TOOL_HEADER}\nP,P,rule_HotLotFIRST,rank_FIFO,,,,,,,,4,A,Fab,")),
        ("route.txt", "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER\nr,1,P,1,min,per_lot"),
        (
            "pmcal.txt",
            "PMCALNAME,PMCALTYPE,MTBPM,MTBPMUNITS,MTTRDIST,MTTR,MTTR2,MTTRUNITS\nM,mtbpm_by_cal,100,min,constant,10,,min",
        ),
        ("attach.txt", "CALNAME,CALTYPE,RESTYPE,RESNAME,FOADIST,FOA,FOAUNITS\nM,pm,stnfam,P,constant,40,min"),
    ]);
    let simulator = simulate(&dataset, minutes(45));
    let maintenance: Vec<SimTime> = tools(&simulator).iter().map(|tool| time_in(tool, ToolState::Maintenance)).collect();
    assert_eq!(maintenance, [minutes(10), minutes(10), minutes(10), minutes(5)]);
}

#[test]
fn wafer_counted_maintenance_waits_for_the_running_lot() {
    // A maintenance every 50 wafers: due after the second lot, it runs 20-30
    // before the third lot.
    let dataset = model(&[
        ("tool.txt", &format!("{TOOL_HEADER}\nP,P,rule_HotLotFIRST,rank_FIFO,,,,,,,,1,A,Fab,")),
        ("route.txt", "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER\nr,1,P,10,min,per_lot"),
        ("order.txt", &orders(&[("A", "p", 0), ("B", "p", 0), ("C", "p", 0)])),
        (
            "pmcal.txt",
            "PMCALNAME,PMCALTYPE,MTBPM,MTBPMUNITS,MTTRDIST,MTTR,MTTR2,MTTRUNITS\nM,mtbpm_by_pieces,50,,constant,10,,min",
        ),
        ("attach.txt", "CALNAME,CALTYPE,RESTYPE,RESNAME,FOADIST,FOA,FOAUNITS\nM,pm,stnfam,P,constant,50,"),
    ]);
    let simulator = simulate(&dataset, minutes(100));
    assert_eq!(completed_cycle_time(transducer(&simulator.network())), minutes(10 + 20 + 40));
    assert_eq!(tools(&simulator)[0].maintenances, 1);
}

#[test]
fn lot_to_lens_dedication_returns_the_lot_to_its_tool() {
    // Both lots use tool 1 and tool 2 of L at step 1 and must return there at
    // step 3. When B reaches step 3 both tools are idle, and the first tool
    // would be woken without the dedication.
    let dataset = model(&[
        (
            "tool.txt",
            &format!(
                "{TOOL_HEADER}\nL,L,rule_HotLotFIRST,rank_FIFO,,,,,,,,2,A,Fab,\nX,X,rule_HotLotFIRST,rank_FIFO,,,,,,,,1,A,Fab,"
            ),
        ),
        (
            "route.txt",
            "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,SVESTN,FORSTEP\nr,1,L,10,min,per_lot,yes,3\nr,2,X,10,min,per_lot,,\nr,3,L,1,min,per_lot,,",
        ),
        ("order.txt", &orders(&[("A", "p", 0), ("B", "p", 0)])),
    ]);
    let simulator = simulate(&dataset, minutes(100));
    let lots: Vec<u64> = tools(&simulator).iter().map(|tool| tool.lots).collect();
    assert_eq!(lots, [2, 2, 2]);
}

#[test]
fn lots_waiting_for_their_dedicated_tool_are_counted_apart() {
    // D uses tool 1 of L at step 1 (0-10) and must return to it at step 3.
    // E holds tool 2 for 0-100 and F tool 1 for 12-112. D, back from X at 20,
    // waits for tool 1 until 112, also while tool 2 is idle from 100.
    let parts = "PARTGRP,PARTFAM,PART,ROUTEFILE,ROUTE
Saleable,f,p,route.txt,r
Saleable,f,q,route.txt,s";
    let route = "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,SVESTN,FORSTEP
r,1,L,10,min,per_lot,yes,3
r,2,X,10,min,per_lot,,
r,3,L,1,min,per_lot,,
s,1,L,100,min,per_lot,,";
    let tools = format!(
        "{TOOL_HEADER}\nL,L,rule_HotLotFIRST,rank_FIFO,,,,,,,,2,A,Fab,\nX,X,rule_HotLotFIRST,rank_FIFO,,,,,,,,1,A,Fab,"
    );
    let dataset = model(&[
        ("tool.txt", &tools),
        ("part.txt", parts),
        ("route.txt", route),
        ("order.txt", &orders(&[("D", "p", 0), ("E", "q", 0), ("F", "q", 12)])),
    ]);
    let simulator = simulate(&dataset, minutes(200));
    let queue = simulator.network().models::<ToolGroup>().next().expect("tool group L").queue_integral_at(simulator.end());
    assert_eq!((queue.group, queue.dedicated), (0, i128::from(minutes(92).as_milliseconds())));
}

#[test]
fn setup_avoidance_completes_the_minimum_run() {
    // Lots needing setups S1, S2, S1, S1 in arrival order: with a minimum run
    // of 3 the tool stays on S1 for all three S1 lots before switching.
    let parts = "PARTGRP,PARTFAM,PART,ROUTEFILE,ROUTE\nSaleable,f,p1,route.txt,r1\nSaleable,f,p2,route.txt,r2";
    let route = "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,SETUP,WHEN\nr1,1,I,10,min,per_lot,S1,need\nr2,1,I,10,min,per_lot,S2,need";
    let setups = "CURSETUP,NEWSETUP,STIME,STUNITS\n,S1,5,min\n,S2,5,min";
    let order = orders(&[("L1", "p1", 0), ("L2", "p2", 0), ("L3", "p1", 0), ("L4", "p1", 0)]);
    let setups_with = |rule: &str| {
        let tool = format!("{TOOL_HEADER}\nI,I,{rule},rank_FIFO,,,,,,,,1,A,Fab,G");
        let dataset = model(&[
            ("tool.txt", &tool),
            ("part.txt", parts),
            ("route.txt", route),
            ("setup.txt", setups),
            ("setupgrp.txt", "SETUPGRP,SETUP,MINRUN\nG,S1,3\n,S2,3"),
            ("order.txt", &order),
        ]);
        tools(&simulate(&dataset, minutes(200)))[0].setups
    };
    assert_eq!(setups_with("rule_LSSU"), 2);
    assert_eq!(setups_with("rule_HotLotFIRST"), 3);
}

/// Two lots through a critical queue time segment of 1 hour from step 1
/// (10 min, two tools) to step 2 (100 min, one tool), loading and unloading
/// 1 min each. Step 1 ends at 11 for both lots, so both are due at step 2 by
/// 71; A starts there at 13 and is unloaded at 114.
fn queue_time_model() -> Dataset {
    model(&[
        (
            "tool.txt",
            &format!(
                "{TOOL_HEADER}\nG1,G1,rule_HotLotFIRST,rank_FIFO,,,1,min,1,min,,2,A,Fab,\nG2,G2,rule_HotLotFIRST,rank_FIFO,,,1,min,1,min,,1,A,Fab,"
            ),
        ),
        (
            "route.txt",
            "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,STEP_CQT,CQT\nr,1,G1,10,min,per_lot,2,1\nr,2,G2,100,min,per_lot,,",
        ),
        ("order.txt", &orders(&[("A", "p", 0), ("B", "p", 0)])),
    ])
}

/// The segments counted by the end of the run, as a window from time zero counts them.
fn queue_times_counted(run: &Run) -> QueueTimeCounts {
    transducer(&run.network()).queue_times_at(run.end())[0].counted()
}

fn milliseconds(time: SimTime) -> i128 {
    i128::from(time.as_milliseconds())
}

#[test]
fn critical_queue_time_is_measured_from_process_end_to_process_start() {
    // B starts at step 2 after A, at 115: B exceeds the limit by 44 min, A is 58 min early.
    let counted = queue_times_counted(&simulate(&queue_time_model(), minutes(300)));
    assert_eq!((counted.segments, counted.violated), (2, 1));
    assert_eq!(counted.violation, milliseconds(minutes(44)));
    assert_eq!(counted.earliness, milliseconds(minutes(58)));
}

#[test]
fn a_lot_held_past_its_deadline_counts_as_violated() {
    // Lots late for step 2 are held there for good, so B never starts. At
    // 100, A, though still processing, closed its segment on time when it
    // started, and B is violated by the 29 min since its deadline; at 300,
    // by 229 min.
    let json = r#"{ "nodes": [{ "id": "late", "formula": "queue_time_left_hours < 0" }], "keys": [], "hold": "late" }"#;
    let strategy = Strategy::from_json(json).unwrap();
    for (end, violation, over_1_2_4_hours) in [(100, 29, [0, 0, 0]), (300, 229, [1, 1, 0])] {
        let counted = queue_times_counted(&simulate_by(&queue_time_model(), Some(&strategy), minutes(end)));
        assert_eq!((counted.segments, counted.violated), (2, 1), "at {end}");
        assert_eq!(counted.violation, milliseconds(minutes(violation)), "at {end}");
        assert_eq!(counted.violated_by, over_1_2_4_hours, "at {end}");
        assert_eq!(counted.earliness, milliseconds(minutes(58)), "at {end}");
    }
}

#[test]
fn rework_repeats_steps_and_sampling_skips_them() {
    // 2000 lots; step 2 sends a lot back to step 1 with probability 1/4, so
    // a lot passes steps 1 and 2 4/3 times on average; step 3 is never sampled.
    // A lot's raw processing time counts the steps it was processed at.
    let dataset = model(&[
        (
            "tool.txt",
            &format!(
                "{TOOL_HEADER}\nS,S,rule_HotLotFIRST,rank_FIFO,,,,,,,,1,A,Fab,\nR,R,rule_HotLotFIRST,rank_FIFO,,,,,,,,1,A,Fab,\nZ,Z,rule_HotLotFIRST,rank_FIFO,,,,,,,,1,A,Fab,"
            ),
        ),
        (
            "route.txt",
            "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,RWKSTEP,REWORK,RWKTYPE,StepPercent\nr,1,S,1,min,per_lot,,,,\nr,2,R,1,min,per_lot,1,25,lot,\nr,3,Z,1,min,per_lot,,,,0",
        ),
        (
            "order.txt",
            "LOT,PART,PRIOR,PIECES,START,RDIST,REPEAT,RUNITS,RPT#,LOTSPERRPT,DUE\nL,p,10,25,01/01/18 00:00:00,constant,10,min,2000,1,01/02/18 00:00:00",
        ),
    ]);
    let simulator = simulate(&dataset, minutes(2000 * 10 + 100));
    let network = simulator.network();
    let transducer = transducer(&network);
    assert_eq!(completed(transducer), 2000);
    let lots: Vec<u64> = tools(&simulator).iter().map(|tool| tool.lots).collect();
    assert_eq!(lots[0], lots[1]);
    assert!(lots[0].abs_diff(2667) < 133, "{} passes of step 1", lots[0]);
    assert_eq!(lots[2], 0);
    // Every lot completed, so the raw time of the steps processed is theirs.
    let mes = network.models::<Mes>().next().expect("an MES");
    let raw_time: i128 = mes.steps().iter().flatten().map(|step| step.raw_time).sum();
    assert_eq!(raw_time, i128::from(minutes(2 * lots[0] as i64).as_milliseconds()));
}

/// Ranking at step 2 of a route whose steps 1-3 form a critical queue time
/// segment of 10 hours; every step takes 60 min per lot.
mod ranking {
    use super::*;

    fn dataset() -> Dataset {
        model(&[
            ("tool.txt", &format!("{TOOL_HEADER}\nG,G,rule_HotLotFIRST,rank_FIFO,,,,,,,,1,A,Fab,")),
            (
                "route.txt",
                "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,STEP_CQT,CQT\nr,1,G,60,min,per_lot,3,10\nr,2,G,60,min,per_lot,,\nr,3,G,60,min,per_lot,,\nr,4,G,60,min,per_lot,,",
            ),
        ])
    }

    fn data(ranks: &[Rank]) -> FabData {
        FabData::new(&dataset(), Some(ranks), None, Some(&FlowFactors::new()))
    }

    fn waiting(seq: u64, due: SimTime, opened: Option<SimTime>) -> Waiting {
        let lot = Lot {
            product: ProductId::new(0),
            priority: 10,
            wafers: 25,
            start: SimTime::ZERO,
            due,
            step: StepIndex::new(1),
            location: None,
            step_started: SimTime::ZERO,
            arrived: minutes(seq as i64),
            processing: Default::default(),
            raw_time: SimTime::ZERO,
            queue_time: opened.map(|opened| QueueTimeWindow {
                from: StepIndex::new(0),
                until: StepIndex::new(2),
                opened,
                limit: SimTime::from_hours(10),
            }),
            dedications: Default::default(),
        };
        Waiting { lot, seq }
    }

    const OFFER: Offer = Offer { setup: None, run: 0, idle: true };

    fn select_by(data: &FabData, now: SimTime, queue: &[Waiting]) -> Option<Selection> {
        Selector::new(data, &Floor::new(1), 0, 0, OFFER, now).select(queue)
    }

    fn select(ranks: &[Rank], now: SimTime, queue: &[Waiting]) -> Option<Selection> {
        select_by(&data(ranks), now, queue)
    }

    fn select_by_strategy(json: &str, now: SimTime, queue: &[Waiting]) -> Option<Selection> {
        let strategy = Strategy::from_json(json).unwrap();
        select_by(&FabData::new(&dataset(), None, Some(&strategy), None), now, queue)
    }

    #[test]
    fn strategy_keys_rank_like_the_criteria() {
        // The critical ratio as a formula: due in 6 h or 4 h for 3 h of work.
        let critical_ratio = r#"{
            "nodes": [{ "id": "cr", "formula": "due_hours / work_left_hours" }],
            "keys": [{ "by": "cr" }]
        }"#;
        let queue = [waiting(1, SimTime::from_hours(6), None), waiting(2, SimTime::from_hours(4), None)];
        assert_eq!(select_by_strategy(critical_ratio, SimTime::ZERO, &queue), Some(Selection::Lot(1)));

        // The queue time critical ratio: 1 h left for 2 h of work against 1 h late; outside a segment last.
        let queue_time_critical_ratio = r#"{
            "nodes": [
                { "id": "ratio", "formula": "queue_time_left_hours / queue_time_work_hours" },
                { "id": "late", "formula": "queue_time_left_hours * queue_time_work_hours" },
                { "id": "qtcr", "formula": "if(queue_time_left_hours > 0, ratio, late)" }
            ],
            "keys": [{ "by": "qtcr" }]
        }"#;
        let day = SimTime::from_days(1);
        let queue = [waiting(1, day, None), waiting(2, day, Some(SimTime::from_hours(2))), waiting(3, day, Some(SimTime::ZERO))];
        let now = SimTime::from_hours(11);
        assert_eq!(select_by_strategy(queue_time_critical_ratio, now, &queue), Some(Selection::Lot(2)));
        assert_eq!(select_by_strategy(queue_time_critical_ratio, now, &queue[..2]), Some(Selection::Lot(1)));
    }

    #[test]
    fn strategy_ties_go_by_the_next_key_then_by_arrival() {
        // Equal priority; the shortest wait first, so the lot that arrived last.
        let queue = [waiting(1, SimTime::from_days(1), None), waiting(2, SimTime::from_days(1), None)];
        let shortest_wait = r#"{ "nodes": [], "keys": [{ "by": "priority" }, { "by": "waiting_hours" }] }"#;
        assert_eq!(select_by_strategy(shortest_wait, minutes(10), &queue), Some(Selection::Lot(1)));
        let priority_only = r#"{ "nodes": [], "keys": [{ "by": "priority" }] }"#;
        assert_eq!(select_by_strategy(priority_only, minutes(10), &queue), Some(Selection::Lot(0)));
    }

    #[test]
    fn strategy_reads_the_lots_and_the_free_tool() {
        // At 5 h, a tool that has started 4 lots since its setup chooses between lot 0, released at
        // 2 h, at step 2 of 4 and lot 1, released at 0, at step 3.
        let day = SimTime::from_days(1);
        let mut queue = [waiting(1, day, None), waiting(2, day, None)];
        queue[0].lot.start = SimTime::from_hours(2);
        queue[1].lot.step = StepIndex::new(2);
        let now = SimTime::from_hours(5);
        let select = |strategy: &str| {
            let strategy = Strategy::from_json(strategy).unwrap();
            let data = FabData::new(&dataset(), None, Some(&strategy), None);
            Selector::new(&data, &Floor::new(1), 0, 0, Offer { run: 4, ..OFFER }, now).select(&queue)
        };
        // A measure of the lots as the key, the smallest or the largest first.
        let by = |measure: &str, largest_first: bool| {
            select(&format!(r#"{{ "nodes": [], "keys": [{{ "by": "{measure}", "largest_first": {largest_first} }}] }}"#))
        };
        assert_eq!([by("age_hours", false), by("age_hours", true)], [Some(Selection::Lot(0)), Some(Selection::Lot(1))]);
        assert_eq!([by("steps_left", false), by("steps_left", true)], [Some(Selection::Lot(1)), Some(Selection::Lot(0))]);

        // Lot 1 if the measure reads `value`, else lot 0, the first to arrive.
        let lot_1_if = |measure: &str, value: f64, then: &str| {
            let key = format!(r#"{{ "id": "key", "formula": "if({measure} == {value}, {then}, 1)" }}"#);
            select(&format!(r#"{{ "nodes": [{key}], "keys": [{{ "by": "key" }}] }}"#))
        };
        // Of the lots, only lot 1 reads `value`: it takes key 0, lot 0 key 1.
        assert_eq!(lot_1_if("age_hours", 5.0, "0"), Some(Selection::Lot(1)));
        assert_eq!(lot_1_if("steps_left", 2.0, "0"), Some(Selection::Lot(1)));
        // Both lots read the tool: then the shorter wait, lot 1, else 1 for both, lot 0.
        assert_eq!(lot_1_if("queue_lots", 2.0, "waiting_hours"), Some(Selection::Lot(1)));
        assert_eq!(lot_1_if("queue_lots", 3.0, "waiting_hours"), Some(Selection::Lot(0)));
        assert_eq!(lot_1_if("setup_run", 4.0, "waiting_hours"), Some(Selection::Lot(1)));
        assert_eq!(lot_1_if("batching", 0.0, "waiting_hours"), Some(Selection::Lot(1)));
    }

    #[test]
    fn strategy_reads_the_queues_ahead_and_holds_lots() {
        // Lot 0 is at step 1, which opens the segment; lot 1 at step 4, the
        // last. At the one tool of the group wait a lot outside a segment and
        // two inside one.
        let day = SimTime::from_days(1);
        let mut queue = [waiting(1, day, None), waiting(2, day, None)];
        (queue[0].lot.step, queue[1].lot.step) = (StepIndex::new(0), StepIndex::new(3));
        let floor = Floor::new(1);
        for opened in [None, Some(SimTime::ZERO), Some(SimTime::ZERO)] {
            floor.arrive(0, &waiting(3, day, opened).lot);
        }
        let select = |json: &str| {
            let strategy = Strategy::from_json(json).unwrap();
            let data = FabData::new(&dataset(), None, Some(&strategy), None);
            Selector::new(&data, &floor, 0, 0, OFFER, SimTime::ZERO).select(&queue)
        };
        // Lot 0 opens a segment ahead of 2 lots per tool and goes on to 3 lots per tool; lot 1 to none.
        let by = |measure: &str| select(&format!(r#"{{ "nodes": [], "keys": [{{ "by": "{measure}", "largest_first": true }}] }}"#));
        assert_eq!([by("segment_queue_per_tool"), by("next_queue_per_tool")], [Some(Selection::Lot(0)), Some(Selection::Lot(0))]);
        let next_queue = r#"{ "nodes": [{ "id": "three", "formula": "next_queue_per_tool == 3" }], "keys": [{ "by": "three" }] }"#;
        assert_eq!(select(next_queue), Some(Selection::Lot(1)));
        // A held lot waits; the dataset's ranking orders the others.
        let hold = |above: u32| select(&format!(r#"{{ "nodes": [{{ "id": "full", "formula": "segment_queue_per_tool > {above}" }}], "keys": [], "hold": "full" }}"#));
        assert_eq!([hold(1), hold(2)], [Some(Selection::Lot(1)), Some(Selection::Lot(0))]);
        assert_eq!(select(r#"{ "nodes": [], "keys": [], "hold": "priority" }"#), None);
    }

    #[test]
    fn queue_time_rules_prefer_lots_in_a_segment() {
        let day = SimTime::from_days(1);
        let queue = [waiting(1, day, None), waiting(2, day, Some(SimTime::ZERO))];
        assert_eq!(select(&[Rank::Fifo], SimTime::ZERO, &queue), Some(Selection::Lot(0)));
        for rank in [Rank::QueueTimeCriticalRatio, Rank::QueueTimeSlack] {
            assert_eq!(select(&[rank, Rank::Fifo], SimTime::ZERO, &queue), Some(Selection::Lot(1)));
        }
    }

    #[test]
    fn queue_time_critical_ratio_ranks_late_lots_by_lateness_times_work() {
        // At 11 h: the lot opened at 0 is 1 h late (-1 h · 2 h), the lot
        // opened at 2 h has 1 h left for 2 h of work (ratio 1/2).
        let now = SimTime::from_hours(11);
        let queue = [waiting(1, SimTime::from_days(1), Some(SimTime::from_hours(2))), waiting(2, SimTime::from_days(1), Some(SimTime::ZERO))];
        assert_eq!(select(&[Rank::QueueTimeCriticalRatio], now, &queue), Some(Selection::Lot(1)));
    }

    #[test]
    fn queue_time_slack_ranks_by_latest_start() {
        // Without waiting (flow factor 1), step 2 gets the whole segment
        // before the exit step: latest start = opened + 10 h - 1 h.
        let queue = [waiting(1, SimTime::from_days(1), Some(SimTime::from_hours(1))), waiting(2, SimTime::from_days(1), Some(SimTime::ZERO))];
        assert_eq!(select(&[Rank::QueueTimeSlack], SimTime::ZERO, &queue), Some(Selection::Lot(1)));
        let data = data(&[Rank::QueueTimeSlack]);
        let share = data.routes[0].slack[1].expect("step 2 is inside the segment");
        assert_eq!(share.latest_start(25), SimTime::from_hours(9));
    }

    #[test]
    fn remaining_work_counts_later_steps_as_expected() {
        // The lot at step 2 (sampled at 50 %) needs its own 60 min in full,
        // step 3 (50 %) 30 min as expected and step 4 (0 %) nothing.
        let dataset = model(&[
            ("tool.txt", &format!("{TOOL_HEADER}\nG,G,rule_HotLotFIRST,rank_FIFO,,,,,,,,1,A,Fab,")),
            (
                "route.txt",
                "ROUTE,STEP,STNFAM,PTIME,PTUNITS,PTPER,StepPercent\nr,1,G,60,min,per_lot,\nr,2,G,60,min,per_lot,50\nr,3,G,60,min,per_lot,50\nr,4,G,60,min,per_lot,0",
            ),
        ]);
        let data = FabData::new(&dataset, None, None, None);
        let lot = waiting(1, SimTime::from_days(1), None).lot;
        assert_eq!(data.remaining_raw_time(&lot, 4), minutes(90));
        assert_eq!(data.remaining_raw_time(&lot, 2), minutes(60));
    }

    #[test]
    fn critical_ratio_compares_slack_to_remaining_work() {
        // Remaining work at step 2 is 3 h: due in 6 h gives 2, due in 4 h gives 4/3.
        let queue = [waiting(1, SimTime::from_hours(6), None), waiting(2, SimTime::from_hours(4), None)];
        assert_eq!(select(&[Rank::CriticalRatio], SimTime::ZERO, &queue), Some(Selection::Lot(1)));
    }
}
