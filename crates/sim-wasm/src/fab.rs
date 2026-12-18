//! The SMT2020 fab: load a dataset, run it, read its reports.

use js_sys::{Array, Float64Array, Function, Object, Reflect, Uint8Array};
use smt2020::{Column, Config, Dataset, Report, SimTime, Simulation, Strategy, Table, Week};
use wasm_bindgen::prelude::*;

/// An SMT2020 dataset, held in WebAssembly memory until freed.
#[wasm_bindgen]
pub struct FabDataset(Dataset);

#[wasm_bindgen]
impl FabDataset {
    /// Loads the AutoSched model `name`. `read(file)` returns the contents of a file of the model
    /// folder as a `Uint8Array`, or `undefined` if the folder has no such file. Only the files the
    /// model uses are read.
    pub fn load(name: &str, read: &Function) -> Result<FabDataset, JsError> {
        Dataset::from_reader(name, |file| {
            let contents = read
                .call1(&JsValue::NULL, &JsValue::from_str(file))
                .map_err(|error| smt2020::Error::new(format!("{file}: {}", describe(&error))))?;
            if contents.is_undefined() {
                return Ok(None);
            }
            let bytes = contents
                .dyn_into::<Uint8Array>()
                .map_err(|_| smt2020::Error::new(format!("{file}: the contents must be a Uint8Array")))?;
            Ok(Some(bytes.to_vec()))
        })
        .map(FabDataset)
        .map_err(js_error)
    }

    #[wasm_bindgen(getter)]
    pub fn name(&self) -> String {
        self.0.name().to_owned()
    }

    #[wasm_bindgen(getter, js_name = toolGroups)]
    pub fn tool_groups(&self) -> usize {
        self.0.tool_group_count()
    }

    #[wasm_bindgen(getter)]
    pub fn tools(&self) -> usize {
        self.0.tool_count()
    }

    #[wasm_bindgen(getter)]
    pub fn products(&self) -> Vec<String> {
        self.0.product_names().map(str::to_owned).collect()
    }
}

/// Runs `dataset` for `days` simulated days, with statistics counting after `warmupDays` and every
/// random stream seeded from `seed`. `strategy` is the JSON of the strategy every tool group ranks
/// its lots by (`docs/strategy.md`); one without keys leaves each tool group its dataset rule.
///
/// `onWeek(week)` sees the fab at the end of every simulated week after the warm-up, as
/// `{ day, wip, released, completed, queueTimes, queueTimeViolations }`: the lots in the fab, and
/// since the warm-up the lots released and completed and the critical queue time segments that lots
/// completed and violated. An exception it throws is ignored.
///
/// Returns `{ transitions, elapsedMs, fab, queueTimes, toolGroups }`, the reports of the statistics
/// window as objects of columns: `Float64Array`s of numbers and arrays of strings.
#[wasm_bindgen(js_name = runFab)]
pub fn run_fab(
    dataset: &FabDataset,
    days: u32,
    warmup_days: u32,
    seed: u32,
    strategy: &str,
    on_week: Function,
) -> Result<Object, JsError> {
    let config = Config {
        seed: u64::from(seed),
        warmup: SimTime::from_days(i64::from(warmup_days)),
        strategy: Some(Strategy::from_json(strategy).map_err(js_error)?),
        ..Config::default()
    };
    let simulation = Simulation::new(&dataset.0, &config, move |week| {
        let _ = on_week.call1(&JsValue::NULL, &week_to_js(week));
    })
    .map_err(js_error)?;
    let run = simulation.run(SimTime::from_days(i64::from(days))).map_err(js_error)?;

    let result = Object::new();
    set(&result, "transitions", &(run.transitions() as f64).into());
    set(&result, "elapsedMs", &(run.elapsed().as_secs_f64() * 1_000.0).into());
    for (name, report) in [
        ("fab", Report::Fab),
        ("queueTimes", Report::QueueTimes),
        ("toolGroups", Report::ToolGroups),
    ] {
        set(&result, name, &table_to_js(run.report(report)).into());
    }
    Ok(result)
}

/// Checks the JSON of a strategy as `runFab` reads it (`docs/strategy.md`); throws an error naming
/// the first mistake.
#[wasm_bindgen(js_name = checkStrategy)]
pub fn check_strategy(strategy: &str) -> Result<(), JsError> {
    Strategy::from_json(strategy).map(drop).map_err(js_error)
}

fn js_error(error: smt2020::Error) -> JsError {
    JsError::new(&error.to_string())
}

/// The message of a thrown JavaScript value.
fn describe(error: &JsValue) -> String {
    error
        .dyn_ref::<js_sys::Error>()
        .map(|error| String::from(error.message()))
        .or_else(|| error.as_string())
        .unwrap_or_else(|| format!("{error:?}"))
}

fn set(object: &Object, name: &str, value: &JsValue) {
    Reflect::set(object, &JsValue::from_str(name), value).expect("setting a property of a plain object");
}

/// One week as `{ day, wip, released, completed, queueTimes, queueTimeViolations }`.
fn week_to_js(week: &Week) -> Object {
    let object = Object::new();
    set(&object, "day", &week.time.total_days().into());
    set(&object, "wip", &(week.wip as f64).into());
    set(&object, "released", &(week.released as f64).into());
    set(&object, "completed", &(week.completed as f64).into());
    set(&object, "queueTimes", &(week.queue_times as f64).into());
    set(&object, "queueTimeViolations", &(week.queue_time_violations as f64).into());
    object
}

/// A table as an object of columns: `Float64Array`s of numbers and arrays of strings.
fn table_to_js(table: Table) -> Object {
    let object = Object::new();
    for (name, column) in table.into_columns() {
        let values: JsValue = match column {
            Column::Int(values) => {
                let values: Vec<f64> = values.iter().map(|&value| value as f64).collect();
                Float64Array::from(values.as_slice()).into()
            }
            Column::Float(values) => Float64Array::from(values.as_slice()).into(),
            Column::Text(values) => values.iter().map(|text| JsValue::from_str(text)).collect::<Array>().into(),
        };
        set(&object, &name, &values);
    }
    object
}
