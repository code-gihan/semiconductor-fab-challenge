//! Consistency of the loaded SMT2020 datasets with the published model
//! description (Kopp et al. 2020; AutoSched model documentation), and of
//! datasets built from edited input tables.
//!
//! Dataset 1 is part of the crate ([`Dataset::hvlm`]). The tests of the
//! others, and of loading a model folder, read the SMT2020 data from the
//! folder `SMT2020_DATA` names, by default `data/SMT2020`, and run with
//! `cargo test -p smt2020 -- --ignored`.

use std::path::PathBuf;

use super::tables::*;
use super::*;
use crate::table::Table;

fn data(path: &str) -> PathBuf {
    let root = std::env::var_os("SMT2020_DATA")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/SMT2020"), PathBuf::from);
    root.join(path)
}

fn load(number: u32) -> Dataset {
    Dataset::load(data(&format!("AutoSched/dataset {number}"))).unwrap()
}

fn tables(number: u32) -> Tables {
    Tables::load(data(&format!("AutoSched/dataset {number}"))).unwrap()
}

fn tool_count(dataset: &Dataset) -> usize {
    dataset.tool_groups.iter().map(|group| group.tools.len()).sum()
}

fn route_lengths(dataset: &Dataset) -> Vec<(&str, usize)> {
    dataset.products.iter().map(|product| (product.route.as_str(), product.steps.len())).collect()
}

fn queue_time_counts(dataset: &Dataset) -> Vec<usize> {
    let count = |product: &ProductSpec| product.steps.iter().filter(|step| step.queue_time.is_some()).count();
    dataset.products.iter().map(count).collect()
}

#[test]
fn dataset_1_high_volume_low_mix() {
    let dataset = Dataset::hvlm().unwrap();
    assert_eq!(dataset.name(), "HVLM_Model");
    assert_eq!(dataset.tool_groups.len(), 106);
    assert_eq!(tool_count(&dataset), 1443);
    assert_eq!(route_lengths(&dataset), [("r_3", 583), ("r_4", 343)]);
    assert_eq!(dataset.orders.len(), 5 + 2256);
    assert_eq!(dataset.setup_times.len(), 13);
    let kinds = dataset.tool_groups.iter().flat_map(|group| &group.downtimes);
    let maintenances = kinds.filter(|kind| matches!(kind, DowntimeKind::Maintenance { .. })).count();
    assert_eq!(maintenances, 292);
    // Breakdowns attach to whole areas (attach.txt, RESTYPE stngrp).
    let areas_with_breakdowns = dataset
        .tool_groups
        .iter()
        .filter(|group| group.downtimes.iter().any(|kind| matches!(kind, DowntimeKind::Breakdown { .. })))
        .map(|group| group.area)
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(areas_with_breakdowns.len(), 11);

    // Of the five release plans (the initial WIP follows them), one releases super hot lots.
    let super_hot: Vec<&OrderSpec> = dataset.orders[..5].iter().filter(|order| order.priority == 30).collect();
    let [super_hot] = super_hot[..] else { panic!("one super hot lot order") };
    assert_eq!(super_hot.priority, 30);
    assert_eq!(super_hot.start, SimTime::ZERO);
    let repeat = super_hot.repeat.as_ref().unwrap();
    assert_eq!((repeat.every, repeat.count), (SimTime::from_milliseconds(1_643_856_600), Some(2000)));
    assert_eq!(super_hot.due, SimTime::from_days(33) + SimTime::from_milliseconds(((5 * 60 + 13) * 60 + 1) * 1000));

    // Travel only within the location of every tool group but the delay.
    let fab = dataset.tool_groups[0].location;
    let elsewhere: Vec<&str> =
        dataset.tool_groups.iter().filter(|group| group.location != fab).map(|group| group.name.as_str()).collect();
    assert_eq!(elsewhere, ["Delay_32"]);
    let travel = Distribution::Uniform { mean: SimTime::from_milliseconds(450_000), half_width: SimTime::from_milliseconds(150_000) };
    assert_eq!(dataset.transport, HashMap::from([((fab, fab), travel)]));
}

#[test]
#[ignore = "needs the SMT2020 data"]
fn dataset_2_low_volume_high_mix() {
    let dataset = load(2);
    assert_eq!(dataset.tool_groups.len(), 106);
    assert_eq!(tool_count(&dataset), 1313);
    let lengths: Vec<usize> = route_lengths(&dataset).iter().map(|(_, length)| *length).collect();
    assert_eq!(lengths, [521, 529, 583, 343, 242, 293, 353, 375, 384, 390]);
    assert_eq!(dataset.orders.len(), 167_129 + 2156);
    assert_eq!(tables(2).wip.len(), 2156);
    // The CQT study (Table 1) lists one more segment per product than the published data.
    assert_eq!(queue_time_counts(&dataset), [29, 38, 41, 25, 11, 27, 24, 20, 23, 26]);
}

#[test]
#[ignore = "needs the SMT2020 data"]
fn dataset_3_with_engineering_lots() {
    let dataset = load(3);
    assert_eq!(tool_count(&dataset), 1535);
    assert_eq!(dataset.products.len(), 3);
    assert_eq!(dataset.orders.len(), 5 + 16_960 + 2489);
    let engineering = dataset.products.iter().find(|product| product.name == "part_E3").unwrap();
    assert_eq!(engineering.family, "product_3");
}

#[test]
#[ignore = "needs the SMT2020 data"]
fn dataset_4_with_engineering_lots() {
    let dataset = load(4);
    assert_eq!(dataset.tool_groups.len(), 106);
    assert_eq!(tool_count(&dataset), 1468);
    assert_eq!(dataset.products.len(), 13);
    assert_eq!(dataset.orders.len(), 33_918 + 167_129 + 2697);
    assert_eq!(queue_time_counts(&dataset).iter().sum::<usize>(), 372);

    let route = &dataset.products[0].steps;
    // The initial WIP follows the releases in the orders.
    let tables = tables(4);
    let wip = WipRow::from_table(&tables.wip).unwrap();
    let row = wip.iter().position(|lot| lot.lot == "Init_Lot_1_1").unwrap();
    let lot = &dataset.orders[tables.releases.len() + row];
    assert_eq!(route[lot.step.index()].name, "519");

    let delay = dataset.tool_groups.iter().find(|group| group.name == "Delay_32").unwrap();
    assert_eq!(delay.tools.len(), 400);
    assert_eq!(dataset.tool_groups.iter().filter(|group| group.location == delay.location).count(), 1);
}

#[test]
fn route_3_mechanisms_are_read() {
    let dataset = Dataset::hvlm().unwrap();
    let route = &dataset.products.iter().find(|product| product.route == "r_3").unwrap().steps;
    let step = |name: &str| route.iter().find(|step| step.name == name).unwrap();
    let index = |name: &str| StepIndex::new(route.iter().position(|step| step.name == name).unwrap());

    let rework = step("67").rework.as_ref().unwrap();
    assert_eq!((rework.probability, rework.step), (Probability::from_parts_per_million(17_000), index("65")));
    assert_eq!(step("3").sampling, Probability::from_parts_per_million(560_000));
    assert_eq!(step("1").unit, ProcessUnit::Batch);
    assert_eq!(step("1").batch, Some(BatchSize { min: 125, max: 150 }));
    assert_eq!(
        step("1").process_time,
        Distribution::Uniform { mean: SimTime::from_milliseconds(30_079_800), half_width: SimTime::from_milliseconds(1_503_990) }
    );
    assert!(route.iter().any(|step| step.save_tool_for.is_some()));
    assert!(route.iter().any(|step| step.interval.is_some()));
}

#[test]
#[ignore = "needs the SMT2020 data"]
fn edited_tables_change_the_dataset() {
    let mut tables = tables(1);
    let dataset = Dataset::from_tables("dataset 1", tables.clone()).unwrap();
    assert_eq!(dataset.orders.len(), load(1).orders.len());

    let mut groups = ToolGroupRow::from_table(&tables.tool_groups).unwrap();
    groups[0].tools += 1;
    groups[0].ranks = "fifo,priority".to_owned();
    tables.tool_groups = ToolGroupRow::to_table(groups);
    let mut setups = SetupRow::from_table(&tables.setups).unwrap();
    setups[0].time_ms += 60_000;
    tables.setups = SetupRow::to_table(setups);
    let mut wip = WipRow::from_table(&tables.wip).unwrap();
    let due_ms = SimTime::from_days(40).as_milliseconds();
    wip.push(WipRow {
        lot: "Extra".to_owned(),
        product: "part_4".to_owned(),
        step: "10".to_owned(),
        priority: 20,
        wafers: 25,
        start_ms: 0,
        due_ms,
    });
    tables.wip = WipRow::to_table(wip);
    let edited = Dataset::from_tables("edited", tables).unwrap();

    assert_eq!(edited.name(), "edited");
    assert_eq!(tool_count(&edited), tool_count(&dataset) + 1);
    assert_eq!(edited.tool_groups[0].ranks, [Rank::Fifo, Rank::Priority]);
    let setups = |data: &Data| data.setup_times.values().fold(SimTime::ZERO, |sum, time| sum + time.mean());
    assert_eq!(setups(&edited), setups(&dataset) + SimTime::from_minutes(1));
    let extra = edited.orders.last().unwrap();
    assert_eq!((extra.priority, extra.due), (20, SimTime::from_days(40)));
    assert_eq!(edited.products[extra.product.index()].steps[extra.step.index()].name, "10");
}

#[test]
#[ignore = "needs the SMT2020 data"]
fn table_errors_name_the_table_and_row() {
    let tables = tables(1);
    let error = |edit: &dyn Fn(&mut Tables)| {
        let mut edited = tables.clone();
        edit(&mut edited);
        Dataset::from_tables("broken", edited).err().expect("the edit is refused").to_string()
    };
    let rule = error(&|tables| {
        let mut groups = ToolGroupRow::from_table(&tables.tool_groups).unwrap();
        groups[2].rule = "fastest".to_owned();
        tables.tool_groups = ToolGroupRow::to_table(groups);
    });
    assert_eq!(rule, "tool_groups row 2: unknown Rule \"fastest\"; expected one of: hot_lot_first, minimum_run");
    let tool_group = error(&|tables| {
        let mut steps = StepRow::from_table(&tables.steps).unwrap();
        steps[1].tool_group = "Nowhere".to_owned();
        tables.steps = StepRow::to_table(steps);
    });
    assert_eq!(tool_group, "steps row 1: route r_3 step 2: tool group Nowhere is not defined");
    let product = error(&|tables| {
        let mut wip = WipRow::from_table(&tables.wip).unwrap();
        wip[3].product = "part_9".to_owned();
        tables.wip = WipRow::to_table(wip);
    });
    assert_eq!(product, "wip row 3: product \"part_9\" is not defined");
    let repeat = error(&|tables| {
        let mut releases = ReleaseRow::from_table(&tables.releases).unwrap();
        releases[0].repeat_every_ms = 0;
        tables.releases = ReleaseRow::to_table(releases);
    });
    assert_eq!(repeat, "releases row 0: repeat_every_ms must be positive for a repeat_count other than 1");
    let column = error(&|tables| tables.fab = Table::new().with("start", vec!["01/01/2018 00:00:00".to_owned()]));
    assert_eq!(column, "fab: unknown column \"start\"; the columns are start_date");
}
