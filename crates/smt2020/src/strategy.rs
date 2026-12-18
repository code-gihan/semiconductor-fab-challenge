//! A dispatching strategy built from components, as players draw it.
//!
//! When a tool is free, the strategy reads the [`Measure`]s of every lot
//! waiting at its tool group, passes them through its components and gives
//! each lot up to [`MAX_KEYS`] sort keys. The tool starts the lot with the
//! smallest first key; lots that tie go by the next key, and lots that tie on
//! every key in arrival order. A value that is not a number (such as
//! `∞ − ∞`) sorts after every number.
//!
//! A strategy is written as JSON; `docs/strategy.md` describes it:
//!
//! ```json
//! {
//!   "name": "Hot lots first",
//!   "nodes": [{ "id": "hot", "op": "multiply", "in": [{ "lot": "priority" }, { "value": -1 }], "at": [232, 24] }],
//!   "keys": [{ "node": "hot" }, { "lot": "due_hours" }]
//! }
//! ```
//!
//! Every component uses only operations that IEEE 754 rounds exactly
//! (`+ − × ÷`, minimum, maximum, comparison), so a strategy gives the same
//! keys natively and in WebAssembly.

use std::cmp::Ordering;
use std::collections::HashMap;

use serde::Deserialize;

use crate::error::{Error, Result};

/// The most components a strategy may have.
pub(crate) const MAX_COMPONENTS: usize = 32;

/// The most sort keys a strategy may have.
pub(crate) const MAX_KEYS: usize = 4;

/// What a strategy reads about a waiting lot when a tool of its tool group
/// is free. Times are in hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Measure {
    /// 10 for a regular lot, 20 for a hot lot and 30 for a super hot lot.
    Priority,
    Wafers,
    /// Since the lot arrived at the tool group.
    WaitingHours,
    /// The mean setup the free tool needs before the lot; 0 if none.
    SetupHours,
    /// The raw processing time of the lot's step.
    ProcessHours,
    /// The raw processing time from the lot's step to the end of its route.
    WorkLeftHours,
    /// Until the lot's due date; negative once it is late.
    DueHours,
    /// 1 inside a critical queue time segment, 0 outside.
    InQueueTime,
    /// Until the exit step of the lot's queue time segment must start;
    /// negative once violated, infinite outside a segment.
    QueueTimeLeftHours,
    /// The raw processing time from the lot's step through the exit step of
    /// its queue time segment; 0 outside a segment.
    QueueTimeWorkHours,
}

/// What a component computes from its inputs, in input order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Operation {
    Add,
    Subtract,
    Multiply,
    Divide,
    /// The smaller input; an input that is not a number gives the other.
    Min,
    /// The larger input; an input that is not a number gives the other.
    Max,
    /// Inputs `a, b, then, else`: `then` if `a compare b` holds, else `else`.
    /// A comparison with a value that is not a number does not hold.
    If { compare: Comparison },
}

impl Operation {
    fn inputs(self) -> usize {
        match self {
            Operation::If { .. } => 4,
            _ => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Comparison {
    Less,
    LessOrEqual,
    Equal,
    GreaterOrEqual,
    Greater,
}

impl Comparison {
    fn holds(self, a: f64, b: f64) -> bool {
        match self {
            Comparison::Less => a < b,
            Comparison::LessOrEqual => a <= b,
            Comparison::Equal => a == b,
            Comparison::GreaterOrEqual => a >= b,
            Comparison::Greater => a > b,
        }
    }
}

/// A strategy as written: components named by `id`, wired by name.
#[derive(Deserialize)]
struct Written {
    /// What the strategy is called; only checked to be text.
    #[serde(rename = "name")]
    _name: Option<String>,
    nodes: Vec<WrittenComponent>,
    keys: Vec<Source>,
}

#[derive(Deserialize)]
struct WrittenComponent {
    id: String,
    #[serde(flatten)]
    operation: Operation,
    #[serde(rename = "in")]
    inputs: Vec<Source>,
    /// Where the editor draws the component; only checked to be a point.
    #[serde(rename = "at")]
    _at: Option<[f64; 2]>,
}

/// Where a component input or a key takes its value from.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    Lot(Measure),
    Node(String),
    Value(f64),
}

/// A source with components named by their place in evaluation order.
#[derive(Clone, Copy, Debug)]
enum Input {
    Lot(Measure),
    Component(usize),
    Value(f64),
}

#[derive(Clone, Copy, Debug)]
struct Component {
    operation: Operation,
    /// The first `operation.inputs()` are used.
    inputs: [Input; 4],
}

/// The sort keys of one lot; a strategy with fewer keys leaves the rest 0.
pub(crate) type Keys = [f64; MAX_KEYS];

/// A checked strategy, its components in evaluation order.
#[derive(Clone, Debug)]
pub struct Strategy {
    components: Vec<Component>,
    keys: Vec<Input>,
}

impl Strategy {
    /// Reads and checks a strategy written as JSON.
    pub fn from_json(json: &str) -> Result<Strategy> {
        let written: Written = serde_json::from_str(json).map_err(|error| Error::new(format!("strategy: {error}")))?;
        compile(&written).map_err(|error| Error::new(format!("strategy: {error}")))
    }

    /// Whether the strategy has no keys: it then leaves each tool group the
    /// ranking its dataset gives it.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// The keys of a lot whose measures `measure` gives.
    pub(crate) fn keys(&self, measure: impl Fn(Measure) -> f64) -> Keys {
        let mut values = [0.0; MAX_COMPONENTS];
        let read = |input: Input, values: &[f64]| match input {
            Input::Lot(which) => measure(which),
            Input::Component(index) => values[index],
            Input::Value(value) => value,
        };
        for (index, component) in self.components.iter().enumerate() {
            let input = |at: usize| read(component.inputs[at], &values);
            values[index] = match component.operation {
                Operation::Add => input(0) + input(1),
                Operation::Subtract => input(0) - input(1),
                Operation::Multiply => input(0) * input(1),
                Operation::Divide => input(0) / input(1),
                Operation::Min => input(0).min(input(1)),
                Operation::Max => input(0).max(input(1)),
                Operation::If { compare } => {
                    if compare.holds(input(0), input(1)) { input(2) } else { input(3) }
                }
            };
        }
        let mut keys = [0.0; MAX_KEYS];
        for (key, &input) in keys.iter_mut().zip(&self.keys) {
            *key = read(input, &values);
        }
        keys
    }
}

/// Orders the keys of two lots: smaller first, key by key, a value that is
/// not a number after every number.
pub(crate) fn compare_keys(a: &Keys, b: &Keys) -> Ordering {
    let order = |a: f64, b: f64| match (a.is_nan(), b.is_nan()) {
        (false, false) => a.partial_cmp(&b).expect("numbers compare"),
        (a, b) => a.cmp(&b),
    };
    a.iter().zip(b).map(|(&a, &b)| order(a, b)).find(|ordering| ordering.is_ne()).unwrap_or(Ordering::Equal)
}

fn compile(written: &Written) -> Result<Strategy> {
    let components = &written.nodes;
    if components.len() > MAX_COMPONENTS {
        return Err(Error::new(format!("a strategy has at most {MAX_COMPONENTS} components")));
    }
    if written.keys.len() > MAX_KEYS {
        return Err(Error::new(format!("a strategy has at most {MAX_KEYS} keys")));
    }
    let mut named: HashMap<&str, usize> = HashMap::new();
    for (index, component) in components.iter().enumerate() {
        if named.insert(&component.id, index).is_some() {
            return Err(Error::new(format!("two components are named {:?}", component.id)));
        }
    }
    // Sources with components by their written place.
    let source = |source: &Source, reader: &str| match source {
        Source::Lot(which) => Ok(Input::Lot(*which)),
        Source::Value(value) => Ok(Input::Value(*value)),
        Source::Node(id) => named
            .get(id.as_str())
            .map(|&index| Input::Component(index))
            .ok_or_else(|| Error::new(format!("{reader} reads component {id:?}, which does not exist"))),
    };
    let mut wired = Vec::with_capacity(components.len());
    for component in components {
        let reader = format!("component {:?}", component.id);
        let expected = component.operation.inputs();
        if component.inputs.len() != expected {
            return Err(Error::new(format!("{reader} takes {expected} inputs, not {}", component.inputs.len())));
        }
        let mut inputs = [Input::Value(0.0); 4];
        for (input, written) in inputs.iter_mut().zip(&component.inputs) {
            *input = source(written, &reader)?;
        }
        wired.push(Component { operation: component.operation, inputs });
    }
    let mut keys = Vec::with_capacity(written.keys.len());
    for (index, key) in written.keys.iter().enumerate() {
        let reader = format!("key {}", index + 1);
        if matches!(key, Source::Value(_)) {
            return Err(Error::new(format!("{reader} is a fixed number: a key must vary from lot to lot")));
        }
        keys.push(source(key, &reader)?);
    }

    // Evaluation order: every component after the components it reads.
    let order = evaluation_order(&wired, |index| &components[index].id)?;
    let mut place = vec![0; wired.len()];
    for (at, &index) in order.iter().enumerate() {
        place[index] = at;
    }
    let renumber = |input: Input| match input {
        Input::Component(index) => Input::Component(place[index]),
        other => other,
    };
    let components = order
        .iter()
        .map(|&index| {
            let component = wired[index];
            Component { inputs: component.inputs.map(renumber), ..component }
        })
        .collect();
    Ok(Strategy { components, keys: keys.into_iter().map(renumber).collect() })
}

/// The components in an order in which each comes after those it reads, or
/// an error naming a component that reads itself through others.
fn evaluation_order<'a>(components: &[Component], id: impl Fn(usize) -> &'a str) -> Result<Vec<usize>> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Done,
    }
    fn visit(at: usize, components: &[Component], marks: &mut [Mark], order: &mut Vec<usize>) -> Result<(), usize> {
        match marks[at] {
            Mark::Done => return Ok(()),
            Mark::Open => return Err(at),
            Mark::New => marks[at] = Mark::Open,
        }
        let component = &components[at];
        for input in &component.inputs[..component.operation.inputs()] {
            if let Input::Component(read) = *input {
                visit(read, components, marks, order)?;
            }
        }
        marks[at] = Mark::Done;
        order.push(at);
        Ok(())
    }
    let mut marks = vec![Mark::New; components.len()];
    let mut order = Vec::with_capacity(components.len());
    for at in 0..components.len() {
        visit(at, components, &mut marks, &mut order)
            .map_err(|looped| Error::new(format!("component {:?} reads its own result", id(looped))))?;
    }
    Ok(order)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of a lot whose measures are their position in this list
    /// times 10: priority 10, wafers 20, …
    fn keys(json: &str) -> Keys {
        const MEASURES: [Measure; 10] = [
            Measure::Priority,
            Measure::Wafers,
            Measure::WaitingHours,
            Measure::SetupHours,
            Measure::ProcessHours,
            Measure::WorkLeftHours,
            Measure::DueHours,
            Measure::InQueueTime,
            Measure::QueueTimeLeftHours,
            Measure::QueueTimeWorkHours,
        ];
        let strategy = Strategy::from_json(json).unwrap();
        strategy.keys(|measure| 10.0 * (MEASURES.iter().position(|&m| m == measure).unwrap() + 1) as f64)
    }

    fn error(json: &str) -> String {
        Strategy::from_json(json).unwrap_err().to_string()
    }

    #[test]
    fn components_compute_in_the_order_they_read_each_other() {
        // Written before the component it reads: (priority − wafers) ÷ 2, then min and max.
        let json = r#"{
            "name": "Every operation",
            "nodes": [
                { "id": "half", "op": "divide", "in": [{ "node": "difference" }, { "value": 2 }], "at": [0, 0] },
                { "id": "difference", "op": "subtract", "in": [{ "lot": "priority" }, { "lot": "wafers" }] },
                { "id": "low", "op": "min", "in": [{ "node": "half" }, { "lot": "due_hours" }] },
                { "id": "high", "op": "max", "in": [{ "node": "half" }, { "lot": "due_hours" }] }
            ],
            "keys": [{ "node": "half" }, { "node": "low" }, { "node": "high" }, { "lot": "work_left_hours" }]
        }"#;
        assert_eq!(keys(json), [-5.0, -5.0, 70.0, 60.0]);
    }

    #[test]
    fn if_chooses_by_its_comparison() {
        let choose = |compare: &str, b: f64| {
            let json = format!(
                r#"{{ "nodes": [{{ "id": "c", "op": "if", "compare": "{compare}",
                    "in": [{{ "lot": "priority" }}, {{ "value": {b} }}, {{ "value": 1 }}, {{ "lot": "wafers" }}] }}],
                    "keys": [{{ "node": "c" }}] }}"#
            );
            keys(&json)[0]
        };
        assert_eq!([choose("less", 10.0), choose("less", 11.0)], [20.0, 1.0]);
        assert_eq!([choose("less_or_equal", 10.0), choose("less_or_equal", 9.0)], [1.0, 20.0]);
        assert_eq!([choose("equal", 10.0), choose("equal", 11.0)], [1.0, 20.0]);
        assert_eq!([choose("greater_or_equal", 10.0), choose("greater_or_equal", 11.0)], [1.0, 20.0]);
        assert_eq!([choose("greater", 9.0), choose("greater", 10.0)], [1.0, 20.0]);
    }

    #[test]
    fn keys_sort_smallest_first_and_not_a_number_last() {
        let infinity_minus_infinity = f64::INFINITY - f64::INFINITY;
        let a = [1.0, 2.0, 0.0, 0.0];
        assert_eq!(compare_keys(&a, &[1.0, 3.0, 0.0, 0.0]), Ordering::Less);
        assert_eq!(compare_keys(&a, &a), Ordering::Equal);
        assert_eq!(compare_keys(&[infinity_minus_infinity, 0.0, 0.0, 0.0], &[f64::INFINITY, 0.0, 0.0, 0.0]), Ordering::Greater);
        assert_eq!(compare_keys(&[-0.0, 0.0, 0.0, 0.0], &[0.0, 0.0, 0.0, 0.0]), Ordering::Equal);
    }

    #[test]
    fn no_keys_leave_the_datasets_ranking() {
        assert!(Strategy::from_json(r#"{ "nodes": [], "keys": [] }"#).unwrap().is_empty());
        assert!(!Strategy::from_json(r#"{ "nodes": [], "keys": [{ "lot": "priority" }] }"#).unwrap().is_empty());
    }

    #[test]
    fn mistakes_are_named() {
        let cases = [
            (r#"{ "nodes": [], "keys": [{ "value": 1 }] }"#, "strategy: key 1 is a fixed number: a key must vary from lot to lot"),
            (r#"{ "nodes": [], "keys": [{ "node": "x" }] }"#, "strategy: key 1 reads component \"x\", which does not exist"),
            (
                r#"{ "nodes": [{ "id": "a", "op": "add", "in": [{ "lot": "priority" }] }], "keys": [] }"#,
                "strategy: component \"a\" takes 2 inputs, not 1",
            ),
            (
                r#"{ "nodes": [{ "id": "a", "op": "add", "in": [{ "value": 1 }, { "value": 1 }] },
                               { "id": "a", "op": "add", "in": [{ "value": 1 }, { "value": 1 }] }], "keys": [] }"#,
                "strategy: two components are named \"a\"",
            ),
            (
                r#"{ "nodes": [{ "id": "a", "op": "add", "in": [{ "node": "b" }, { "value": 1 }] },
                               { "id": "b", "op": "max", "in": [{ "node": "a" }, { "value": 1 }] }], "keys": [] }"#,
                "strategy: component \"a\" reads its own result",
            ),
        ];
        for (json, message) in cases {
            assert_eq!(error(json), message);
        }
        assert!(error(r#"{ "nodes": [{ "id": "a", "op": "if", "in": [] }], "keys": [] }"#).contains("missing field `compare`"));
        assert!(error(r#"{ "nodes": [], "keys": [{ "lot": "colour" }] }"#).contains("unknown variant `colour`"));
        assert!(error(r#"{ "keys": [] }"#).contains("missing field `nodes`"));
        assert!(error(r#"{ "name": 1, "nodes": [], "keys": [] }"#).contains("expected a string"));
        let misplaced = r#"{ "nodes": [{ "id": "a", "op": "add", "in": [{ "value": 1 }, { "value": 1 }], "at": "here" }], "keys": [] }"#;
        assert!(error(misplaced).contains("expected an array of length 2"));
        let many = format!(r#"{{ "nodes": [], "keys": [{}] }}"#, [r#"{ "lot": "priority" }"#; MAX_KEYS + 1].join(","));
        assert_eq!(error(&many), "strategy: a strategy has at most 4 keys");
    }
}
