//! Translation of an AutoSched AP text model into input [`Tables`].
//!
//! `options.def` lists the input files; entries starting with the comment
//! character are disabled. Features of AutoSched that SMT2020 does not use are
//! rejected with an error instead of being silently ignored. Errors of the
//! files name the file and line; the rules between the tables are checked
//! when the dataset is built from them.

use super::sheet::{Row, Sheet, decode, format_date, parse_date};
use super::tables::*;
use super::{BatchCriterion, Distribution, ProcessUnit, Rank, Rule, Wake};
use crate::error::{Error, Result};

/// Reads the model; `read` returns the bytes of a file of the model folder.
pub(super) fn parse(read: &mut dyn FnMut(&str) -> Result<Vec<u8>>) -> Result<Tables> {
    let options = Options::parse(&decode("options.def", &read("options.def")?)?);
    options.check_supported()?;
    let start_date = options.start_date()?;
    let mut sheet = |file: &str| Sheet::parse(file, &read(file)?);
    let mut sheets = |key: &str| -> Result<Vec<Sheet>> { options.files(key).into_iter().map(&mut sheet).collect() };
    let station_sheets = sheets("STATION_FILES")?;
    let product_sheets = sheets("PRODUCT_FILES")?;
    // The order files are by far the largest: their text is let go as soon as it is read into rows.
    let (releases, wip) = orders(&sheets("ORDER_FILES")?, start_date)?;
    let setup_sheets = sheets("SETUP_FILES")?;
    let setup_group_sheets = sheets("SETUPGROUP_FILES")?;
    let transport_sheets = sheets("FROMTO_FILES")?;
    let calendar_sheets = if options.flag("USE_CALENDARS(Y/N)", true) {
        [sheets("DOWNCAL_FILES")?, sheets("PMCAL_FILES")?, sheets("ATTACH_FILES")?]
    } else {
        [Vec::new(), Vec::new(), Vec::new()]
    };
    // AutoSched reads each product's route from the file named in `ROUTEFILE`.
    let mut route_files: Vec<&str> = Vec::new();
    for row in product_sheets.iter().flat_map(Sheet::rows) {
        let file = row.required("ROUTEFILE")?;
        if !route_files.contains(&file) {
            route_files.push(file);
        }
    }
    let route_sheets = route_files.into_iter().map(&mut sheet).collect::<Result<Vec<_>>>()?;

    let tool_groups = tool_groups(&station_sheets)?;
    let [downcal, pmcal, attach] = &calendar_sheets;
    let (breakdowns, maintenances) = downtimes(downcal, pmcal, attach)?;
    Ok(Tables {
        fab: FabRow::to_table(vec![FabRow { start_date: format_date(start_date) }]),
        min_runs: MinRunRow::to_table(min_runs(&setup_group_sheets, &station_sheets)?),
        setups: SetupRow::to_table(setups(&setup_sheets)?),
        tool_groups: ToolGroupRow::to_table(tool_groups),
        breakdowns: BreakdownRow::to_table(breakdowns),
        maintenances: MaintenanceRow::to_table(maintenances),
        products: ProductRow::to_table(products(&product_sheets)?),
        steps: StepRow::to_table(steps(&route_sheets)?),
        releases: ReleaseRow::to_table(releases),
        wip: WipRow::to_table(wip),
        transport: TransportRow::to_table(transport(&transport_sheets)?),
    })
}

/// `options.def`: one setting per line as `KEY<TAB>value...`; a line with an
/// empty key continues the setting above it. The file has no header line.
struct Options {
    lines: Vec<(String, Vec<String>)>,
}

impl Options {
    fn parse(text: &str) -> Options {
        let mut lines = Vec::new();
        let mut key = String::new();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let mut cells = line.split('\t').map(str::trim);
            if let Some(first) = cells.next().filter(|first| !first.is_empty()) {
                key = first.to_owned();
            }
            lines.push((key.clone(), cells.map(str::to_owned).collect()));
        }
        Options { lines }
    }

    fn value(&self, key: &str) -> Option<&str> {
        let (_, values) = self.lines.iter().find(|(name, _)| name == key)?;
        values.first().map(String::as_str).filter(|value| !value.is_empty())
    }

    fn flag(&self, key: &str, default: bool) -> bool {
        self.value(key).map_or(default, |value| value == "Y")
    }

    /// Enabled input files listed under `key`.
    fn files(&self, key: &str) -> Vec<&str> {
        let comment = self.value("COMMENT_CHARACTER");
        self.lines
            .iter()
            .filter(|(name, values)| name == key && values.first().is_some_and(|kind| kind == "file"))
            .filter_map(|(_, values)| values.get(1).map(String::as_str))
            .filter(|file| !file.is_empty() && !comment.is_some_and(|mark| file.starts_with(mark)))
            .collect()
    }

    fn start_date(&self) -> Result<i64> {
        let text = self.value("SIM_START").unwrap_or_default();
        parse_date(text).ok_or_else(|| Error::new(format!("options.def: SIM_START {text:?} is not a date")))
    }

    fn check_supported(&self) -> Result<()> {
        for key in ["PMORDER_FILES", "OPERATOR_FILES", "BOM_FILES", "PROCESS_FILES"] {
            if !self.files(key).is_empty() {
                return Err(Error::new(format!("options.def: {key} are not supported")));
            }
        }
        // With N, a cascade interval covers processing only and setups are not
        // added to it; AutoSched's default is Y.
        if self.flag("SEQ_ADDS_SETUP_DELAYS", true) {
            return Err(Error::new("options.def: only SEQ_ADDS_SETUP_DELAYS N is supported"));
        }
        Ok(())
    }
}

/// The three distribution columns of the input tables.
fn distribution(row: &Row, kind: &str, first: &str, second: &str, units: &str) -> Result<(String, i64, i64)> {
    row.distribution(kind, first, second, units).map(Distribution::columns)
}

/// `setupgrp.txt`: the minimum run length (`MINRUN`) of each setup of the
/// setup groups that tool groups use (`SETUPGRP` in `tool.txt`).
fn min_runs(sheets: &[Sheet], station_sheets: &[Sheet]) -> Result<Vec<MinRunRow>> {
    let mut groups: Vec<(&str, Vec<MinRunRow>)> = Vec::new();
    for sheet in sheets {
        let mut group = None;
        for row in sheet.rows() {
            group = row.optional("SETUPGRP").or(group);
            let group = group.ok_or_else(|| row.error("SETUPGRP is empty"))?;
            for criterion in ["MINQUEUE", "MAXQUEUE", "MINNUMSTN", "MAXNUMSTN"] {
                if row.optional(criterion).is_some() {
                    return Err(row.error(format!("{criterion} is not supported")));
                }
            }
            let run = MinRunRow { setup: row.required("SETUP")?.to_owned(), lots: row.number("MINRUN")? };
            match groups.iter_mut().find(|(name, _)| *name == group) {
                Some((_, runs)) => runs.push(run),
                None => groups.push((group, vec![run])),
            }
        }
    }
    let mut used: Vec<&str> = Vec::new();
    for row in station_sheets.iter().flat_map(Sheet::rows) {
        if let Some(group) = row.optional("SETUPGRP") {
            if !groups.iter().any(|(name, _)| *name == group) {
                return Err(row.error(format!("setup group {group} is not defined")));
            }
            used.push(group);
        }
    }
    Ok(groups.into_iter().filter(|(name, _)| used.contains(name)).flat_map(|(_, runs)| runs).collect())
}

/// `setup.txt`: setup durations; an empty `CURSETUP` means "from any setup".
fn setups(sheets: &[Sheet]) -> Result<Vec<SetupRow>> {
    let mut setups = Vec::new();
    for row in sheets.iter().flat_map(Sheet::rows) {
        let (time_distribution, time_ms, time_offset_ms) = distribution(&row, "SDIST", "STIME", "STIME2", "STUNITS")?;
        setups.push(SetupRow {
            from_setup: row.text("CURSETUP").to_owned(),
            to_setup: row.required("NEWSETUP")?.to_owned(),
            time_distribution,
            time_ms,
            time_offset_ms,
        });
    }
    Ok(setups)
}

/// `tool.txt`: one line per tool group; lines with an empty `STNFAM` add
/// further ranking criteria to the group above. The tools of a group are
/// named after it.
fn tool_groups(sheets: &[Sheet]) -> Result<Vec<ToolGroupRow>> {
    let mut groups: Vec<ToolGroupRow> = Vec::new();
    for row in sheets.iter().flat_map(Sheet::rows) {
        let Some(name) = row.optional("STNFAM") else {
            let group = groups.last_mut().ok_or_else(|| row.error("STNFAM is empty"))?;
            if let Some(rank) = row.optional("FWLRANK") {
                group.ranks = format!("{},{}", group.ranks, rank_named(&row, rank)?.name());
            }
            if let Some(wake) = row.optional("WAKERESRANK") {
                group.wake = wake_named(&row, wake)?.name().to_owned();
            }
            continue;
        };
        let batching = match row.optional("BATCHCRITF") {
            None => Vec::new(),
            Some(criteria) => {
                if row.text("BATCHPER") != "piece" {
                    return Err(row.error("only BATCHPER piece is supported"));
                }
                // `|` is AutoSched's default sub-field delimiter.
                criteria.split('|').map(|criterion| criterion_named(&row, criterion.trim())).collect::<Result<_>>()?
            }
        };
        if row.flag("PRERULERWL")? {
            return Err(row.error("PRERULERWL yes is not supported"));
        }
        let handling = |time: &str, units: &str| row.optional(time).map_or(Ok(0), |_| row.millis(time, units));
        groups.push(ToolGroupRow {
            tool_group: name.to_owned(),
            area: row.required("STNGRP")?.to_owned(),
            location: row.required("STNFAMLOC")?.to_owned(),
            tools: row.number("STNQTY")?,
            capacity: row.optional("STNCAP").map_or(Ok(1), |_| row.number("STNCAP"))?,
            batching: batching.iter().map(|criterion: &BatchCriterion| criterion.name()).collect::<Vec<_>>().join(","),
            rule: rule_named(&row, row.required("RULE")?)?.name().to_owned(),
            ranks: rank_named(&row, row.required("FWLRANK")?)?.name().to_owned(),
            wake: row
                .optional("WAKERESRANK")
                .map_or(Ok(Wake::LongestIdle), |wake| wake_named(&row, wake))?
                .name()
                .to_owned(),
            load_ms: handling("LTIME", "LTUNITS")?,
            unload_ms: handling("ULTIME", "ULTUNITS")?,
        });
    }
    Ok(groups)
}

fn rule_named(row: &Row, name: &str) -> Result<Rule> {
    match name {
        "rule_HotLotFIRST" => Ok(Rule::HotLotFirst),
        "rule_LSSU" => Ok(Rule::MinimumRun),
        other => Err(row.error(format!("rule {other} is not supported"))),
    }
}

fn rank_named(row: &Row, name: &str) -> Result<Rank> {
    match name {
        "rank_HP" => Ok(Rank::Priority),
        "rank_RSETUP" => Ok(Rank::LeastSetup),
        "rank_FIFO" => Ok(Rank::Fifo),
        "rank_CR" => Ok(Rank::CriticalRatio),
        other => Err(row.error(format!("ranking {other} is not supported"))),
    }
}

fn wake_named(row: &Row, name: &str) -> Result<Wake> {
    match name {
        "wake_LeastSetupTime" => Ok(Wake::LeastSetupTime),
        other => Err(row.error(format!("tool choice {other} is not supported"))),
    }
}

fn criterion_named(row: &Row, name: &str) -> Result<BatchCriterion> {
    match name {
        "crit_sameroutestep" => Ok(BatchCriterion::SameRouteStep),
        "crit_samepartfam" => Ok(BatchCriterion::SameProductFamily),
        "crit_samestepname" => Ok(BatchCriterion::SameStepName),
        other => Err(row.error(format!("batch criterion {other} is not supported"))),
    }
}

/// The breakdown (`downcal.txt`) and maintenance (`pmcal.txt`) calendars as
/// `attach.txt` attaches them: `stngrp` to every tool group of an area,
/// `stnfam` to one tool group.
fn downtimes(downcal: &[Sheet], pmcal: &[Sheet], attach: &[Sheet]) -> Result<(Vec<BreakdownRow>, Vec<MaintenanceRow>)> {
    let mut failures = Vec::new();
    for row in downcal.iter().flat_map(Sheet::rows) {
        if row.required("DOWNCALTYPE")? != "mttf_by_cal" {
            return Err(row.error("only DOWNCALTYPE mttf_by_cal is supported"));
        }
        let time_to_failure = distribution(&row, "MTTFDIST", "MTTF", "MTTF2", "MTTFUNITS")?;
        let repair = distribution(&row, "MTTRDIST", "MTTR", "MTTR2", "MTTRUNITS")?;
        failures.push((row.required("DOWNCALNAME")?.to_owned(), time_to_failure, repair));
    }
    let mut services = Vec::new();
    for row in pmcal.iter().flat_map(Sheet::rows) {
        // (counter, every_ms, every_wafers)
        let every = match row.required("PMCALTYPE")? {
            "mtbpm_by_cal" => ("time", row.millis("MTBPM", "MTBPMUNITS")?, 0),
            "mtbpm_by_pieces" => ("wafers", 0, row.number("MTBPM")?),
            other => return Err(row.error(format!("PMCALTYPE {other} is not supported"))),
        };
        let duration = distribution(&row, "MTTRDIST", "MTTR", "MTTR2", "MTTRUNITS")?;
        services.push((row.required("PMCALNAME")?.to_owned(), every, duration));
    }
    let (mut breakdowns, mut maintenances) = (Vec::new(), Vec::new());
    for row in attach.iter().flat_map(Sheet::rows) {
        let calendar = row.required("CALNAME")?;
        let unknown = || row.error(format!("calendar {calendar} is not defined"));
        let scope = match row.required("RESTYPE")? {
            "stngrp" => "area",
            "stnfam" => "tool_group",
            other => return Err(row.error(format!("RESTYPE {other} is not supported"))),
        };
        let (scope, target) = (scope.to_owned(), row.required("RESNAME")?.to_owned());
        match row.required("CALTYPE")? {
            "down" => {
                let (_, time_to_failure, repair) =
                    failures.iter().find(|(name, ..)| name == calendar).ok_or_else(unknown)?;
                let (first_distribution, first_ms, first_offset_ms) =
                    distribution(&row, "FOADIST", "FOA", "FOA2", "FOAUNITS")?;
                breakdowns.push(BreakdownRow {
                    breakdown: calendar.to_owned(),
                    scope,
                    target,
                    time_to_failure_distribution: time_to_failure.0.clone(),
                    time_to_failure_ms: time_to_failure.1,
                    time_to_failure_offset_ms: time_to_failure.2,
                    repair_distribution: repair.0.clone(),
                    repair_ms: repair.1,
                    repair_offset_ms: repair.2,
                    first_distribution,
                    first_ms,
                    first_offset_ms,
                });
            }
            "pm" => {
                let (_, (counter, every_ms, every_wafers), duration) =
                    services.iter().find(|(name, ..)| name == calendar).ok_or_else(unknown)?;
                if !matches!(row.text("FOADIST"), "" | "constant") {
                    return Err(row.error("maintenance FOADIST must be constant"));
                }
                let (first_ms, first_wafers) =
                    if *counter == "time" { (row.millis("FOA", "FOAUNITS")?, 0) } else { (0, row.number("FOA")?) };
                maintenances.push(MaintenanceRow {
                    maintenance: calendar.to_owned(),
                    scope,
                    target,
                    counter: (*counter).to_owned(),
                    every_ms: *every_ms,
                    every_wafers: *every_wafers,
                    first_ms,
                    first_wafers,
                    duration_distribution: duration.0.clone(),
                    duration_ms: duration.1,
                    duration_offset_ms: duration.2,
                });
            }
            other => return Err(row.error(format!("CALTYPE {other} is not supported"))),
        }
    }
    Ok((breakdowns, maintenances))
}

/// `part.txt`: each product with its family and route.
fn products(sheets: &[Sheet]) -> Result<Vec<ProductRow>> {
    sheets
        .iter()
        .flat_map(Sheet::rows)
        .map(|row| {
            Ok(ProductRow {
                product: row.required("PART")?.to_owned(),
                family: row.required("PARTFAM")?.to_owned(),
                route: row.required("ROUTE")?.to_owned(),
            })
        })
        .collect()
}

/// The route files: one line per step, in processing order.
fn steps(sheets: &[Sheet]) -> Result<Vec<StepRow>> {
    let mut steps = Vec::new();
    for row in sheets.iter().flat_map(Sheet::rows) {
        let unit = match row.required("PTPER")? {
            "per_lot" => ProcessUnit::Lot,
            "per_piece" => ProcessUnit::Wafer,
            "per_batch" => ProcessUnit::Batch,
            other => return Err(row.error(format!("PTPER {other} is not supported"))),
        };
        let (batch_min, batch_max) =
            if unit == ProcessUnit::Batch { (row.number("BATCHMN")?, row.number("BATCHMX")?) } else { (0, 0) };
        let cascade_interval_ms = match (row.optional("BatchInterval"), row.optional("PartInterval"), unit) {
            (None, None, _) => 0,
            (Some(_), None, ProcessUnit::Lot) => row.millis("BatchInterval", "BatchIntUnits")?,
            (None, Some(_), ProcessUnit::Wafer) => row.millis("PartInterval", "PartIntUnits")?,
            _ => return Err(row.error("BatchInterval needs per_lot and PartInterval per_piece, not both")),
        };
        let setup = row.text("SETUP");
        let (setup_when, (setup_time_distribution, setup_time_ms, setup_time_offset_ms)) = match setup {
            "" => (String::new(), (String::new(), 0, 0)),
            _ => {
                let time = match row.optional("STIME") {
                    None => (String::new(), 0, 0),
                    Some(_) => Distribution::Constant(row.duration("STIME", "STUNITS")?).columns(),
                };
                (row.required("WHEN")?.to_owned(), time)
            }
        };
        let (rework_step, rework_percent) = match row.optional("REWORK") {
            None => ("", 0.0),
            Some(_) => {
                if row.text("RWKTYPE") != "lot" {
                    return Err(row.error("only RWKTYPE lot is supported"));
                }
                (row.required("RWKSTEP")?, percent(row.percent("REWORK")?))
            }
        };
        let queue_time_step = row.text("STEP_CQT");
        // CQTUNITS defaults to hours (userdef.txt).
        let queue_time_limit_ms = match queue_time_step {
            "" => 0,
            _ => row.time("CQT", row.optional("CQTUNITS").unwrap_or("hr"))?.as_milliseconds(),
        };
        let (process_time_distribution, process_time_ms, process_time_offset_ms) =
            distribution(&row, "PDIST", "PTIME", "PTIME2", "PTUNITS")?;
        steps.push(StepRow {
            route: row.required("ROUTE")?.to_owned(),
            step: row.required("STEP")?.to_owned(),
            description: row.text("DESC").to_owned(),
            tool_group: row.required("STNFAM")?.to_owned(),
            process_unit: unit.name().to_owned(),
            process_time_distribution,
            process_time_ms,
            process_time_offset_ms,
            cascade_interval_ms,
            batch_min,
            batch_max,
            setup: setup.to_owned(),
            setup_when,
            setup_time_distribution,
            setup_time_ms,
            setup_time_offset_ms,
            dedication_step: if row.flag("SVESTN")? { row.required("FORSTEP")?.to_owned() } else { String::new() },
            rework_percent,
            rework_step: rework_step.to_owned(),
            sampling_percent: row
                .optional("StepPercent")
                .map_or(Ok(100.0), |_| row.percent("StepPercent").map(percent))?,
            queue_time_step: queue_time_step.to_owned(),
            queue_time_limit_ms,
        });
    }
    Ok(steps)
}

/// A probability as the percentage the input tables hold.
fn percent(probability: super::Probability) -> f64 {
    f64::from(probability.parts_per_million()) / 10_000.0
}

/// Order files: repeated releases (`REPEAT` given), explicit lot lists, and
/// the initial WIP (`CURSTEP` given).
fn orders(sheets: &[Sheet], start_date: i64) -> Result<(Vec<ReleaseRow>, Vec<WipRow>)> {
    let (mut releases, mut wip) = (Vec::new(), Vec::new());
    for row in sheets.iter().flat_map(Sheet::rows) {
        // Super hot lots reserve a tool at their next step only when flagged as
        // HOTLOT; no SMT2020 dataset flags a lot.
        if row.flag("HOTLOT")? {
            return Err(row.error("HOTLOT yes (tool reservation) is not supported"));
        }
        let lot = row.required("LOT")?.to_owned();
        let product = row.required("PART")?.to_owned();
        let priority = row.number("PRIOR")?;
        let wafers = row.number("PIECES")?;
        let start_ms = row.date("START")? - start_date;
        let due_ms = row.date("DUE")? - start_date;
        if let Some(step) = row.optional("CURSTEP") {
            if row.optional("REPEAT").is_some() {
                return Err(row.error("lots of the initial WIP (CURSTEP) do not repeat"));
            }
            wip.push(WipRow { lot, product, step: step.to_owned(), priority, wafers, start_ms, due_ms });
            continue;
        }
        let (repeat_every_ms, repeat_count) = match row.optional("REPEAT") {
            None => (0, 1),
            Some(_) => {
                if !matches!(row.text("RDIST"), "" | "constant") {
                    return Err(row.error("only RDIST constant is supported"));
                }
                if !matches!(row.text("LOTSPERRPT"), "" | "1") {
                    return Err(row.error("only LOTSPERRPT 1 is supported"));
                }
                let count: i64 = row.number("RPT#")?;
                if count < 1 {
                    return Err(row.error("RPT# must be at least 1"));
                }
                (row.millis("REPEAT", "RUNITS")?, count)
            }
        };
        releases.push(ReleaseRow { lot, product, priority, wafers, start_ms, due_ms, repeat_every_ms, repeat_count });
    }
    Ok((releases, wip))
}

/// `fromto.txt`: travel time distributions between locations.
fn transport(sheets: &[Sheet]) -> Result<Vec<TransportRow>> {
    let mut lanes = Vec::new();
    for row in sheets.iter().flat_map(Sheet::rows) {
        let (time_distribution, time_ms, time_offset_ms) = distribution(&row, "DDIST", "DTIME", "DTIME2", "DUNITS")?;
        lanes.push(TransportRow {
            from_location: row.required("FROMLOC")?.to_owned(),
            to_location: row.required("TOLOC")?.to_owned(),
            time_distribution,
            time_ms,
            time_offset_ms,
        });
    }
    Ok(lanes)
}
