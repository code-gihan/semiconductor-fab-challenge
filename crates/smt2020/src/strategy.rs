//! A dispatching strategy as players draw it: named formulas, a start order
//! and a hold.
//!
//! When a tool is free, the strategy reads the [`LotMeasure`]s of every lot
//! waiting at its tool group and the [`ToolMeasure`]s of the tool, works out
//! its formulas and gives each lot up to [`MAX_KEYS`] sort keys. The tool
//! starts the lot that comes first by the first key: the smallest value, or
//! the largest for a key marked `largest_first`. Lots that tie go by the next
//! key, and lots that tie on every key in arrival order. A value that is not a
//! number (such as `∞ − ∞`) comes after every number. A lot whose hold is a
//! number other than 0 is not started now: it waits for the next choice.
//!
//! A strategy is written as JSON; `docs/strategy.md` describes it:
//!
//! ```json
//! {
//!   "name": "Hot lots first, then the least slack",
//!   "nodes": [
//!     { "id": "slack", "formula": "due_hours - work_left_hours", "at": [232, 24] },
//!     { "id": "full", "formula": "segment_queue_per_tool > 3", "at": [232, 168] }
//!   ],
//!   "keys": [{ "by": "priority", "largest_first": true }, { "by": "slack" }],
//!   "hold": "full"
//! }
//! ```
//!
//! A formula reads numbers, measures and other formulas by their names, with
//! `+ - * / ^`, the comparisons `< <= == >= >` (1 if they hold, else 0) and the
//! functions `min`, `max`, `abs`, `exp`, `log`, `floor` and
//! `if(condition, then, else)`.
//!
//! A strategy gives the same keys natively, where the ranking scores it, and
//! in WebAssembly, where players run it. Arithmetic, minimum, maximum,
//! comparison, absolute value and rounding down are exact in IEEE 754. The
//! exponential, the logarithm and the power are not, and the platforms' own
//! libraries differ in the last bit, so they come from the `libm` crate: the
//! same code on both.

use std::cmp::Ordering;
use std::collections::HashMap;

use serde::Deserialize;

use crate::error::{Error, Result};

/// The most formulas a strategy may have.
pub(crate) const MAX_COMPONENTS: usize = 32;

/// The most sort keys a strategy may have.
pub(crate) const MAX_KEYS: usize = 4;

/// The longest formula, in characters; it bounds how deeply a formula nests.
const MAX_FORMULA: usize = 500;

/// What a strategy reads about a waiting lot when a tool of its tool group
/// is free. Times are in hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LotMeasure {
    /// 10 for a regular lot, 20 for a hot lot and 30 for a super hot lot.
    Priority,
    Wafers,
    /// Since the lot arrived at the tool group.
    WaitingHours,
    /// Since the lot was released: its cycle time so far.
    AgeHours,
    /// The mean setup the free tool needs before the lot; 0 if none.
    SetupHours,
    /// The raw processing time of the lot's step.
    ProcessHours,
    /// The raw processing time from the lot's step to the end of its route.
    WorkLeftHours,
    /// The steps of the lot's route from its step to the end, its step included.
    StepsLeft,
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
    /// The lots waiting at the tool group of the next step of the lot's
    /// route, per tool of that group; 0 at the last step.
    NextQueuePerTool,
    /// If finishing the lot's step opens a critical queue time segment: the
    /// most lots inside a segment waiting at one tool group of its later
    /// steps, per tool of that group, which the stopping strategy of the CQT
    /// study counts; else 0.
    SegmentQueuePerTool,
}

names!(LotMeasure {
    Priority => "priority",
    Wafers => "wafers",
    WaitingHours => "waiting_hours",
    AgeHours => "age_hours",
    SetupHours => "setup_hours",
    ProcessHours => "process_hours",
    WorkLeftHours => "work_left_hours",
    StepsLeft => "steps_left",
    DueHours => "due_hours",
    InQueueTime => "in_queue_time",
    QueueTimeLeftHours => "queue_time_left_hours",
    QueueTimeWorkHours => "queue_time_work_hours",
    NextQueuePerTool => "next_queue_per_tool",
    SegmentQueuePerTool => "segment_queue_per_tool",
});

/// What a strategy reads about the free tool and its tool group. It is the
/// same for every waiting lot, so a strategy reads it to choose its rule by
/// the situation, never as a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolMeasure {
    /// The lots waiting at the tool group, whether the tool may take them or not.
    QueueLots,
    /// The lots the tool has started since its last setup.
    SetupRun,
    /// 1 at a tool group that processes batches, 0 elsewhere.
    Batching,
}

names!(ToolMeasure {
    QueueLots => "queue_lots",
    SetupRun => "setup_run",
    Batching => "batching",
});

/// A formula, the formulas it reads named by their place in evaluation order.
#[derive(Clone, Debug)]
enum Formula {
    Number(f64),
    Lot(LotMeasure),
    Tool(ToolMeasure),
    Component(usize),
    Negate(Box<Formula>),
    Binary(Binary, Box<[Formula; 2]>),
    Function(Function, Box<Formula>),
    /// `then` if the condition is a number other than 0, else `else`.
    If(Box<[Formula; 3]>),
}

#[derive(Clone, Copy, Debug)]
enum Binary {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    /// The smaller input; an input that is not a number gives the other.
    Min,
    /// The larger input; an input that is not a number gives the other.
    Max,
    /// 1 if the comparison holds, else 0. A comparison with a value that is
    /// not a number does not hold.
    Compare(Comparison),
}

#[derive(Clone, Copy, Debug)]
enum Comparison {
    Less,
    LessOrEqual,
    Equal,
    GreaterOrEqual,
    Greater,
}

#[derive(Clone, Copy, Debug)]
enum Function {
    Abs,
    Exp,
    /// The natural logarithm: `−∞` at 0, not a number below.
    Log,
    Floor,
}

impl Binary {
    fn apply(self, a: f64, b: f64) -> f64 {
        match self {
            Binary::Add => a + b,
            Binary::Subtract => a - b,
            Binary::Multiply => a * b,
            Binary::Divide => a / b,
            Binary::Power => libm::pow(a, b),
            Binary::Min => a.min(b),
            Binary::Max => a.max(b),
            Binary::Compare(comparison) => f64::from(u8::from(comparison.holds(a, b))),
        }
    }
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

impl Function {
    fn apply(self, a: f64) -> f64 {
        match self {
            Function::Abs => a.abs(),
            Function::Exp => libm::exp(a),
            Function::Log => libm::log(a),
            Function::Floor => a.floor(),
        }
    }
}

impl Formula {
    /// The value for a lot whose measures `lot` gives, chosen by a tool whose
    /// measures `tool` gives, where `components` holds the values of the
    /// formulas evaluated before.
    fn value(&self, lot: &impl Fn(LotMeasure) -> f64, tool: &impl Fn(ToolMeasure) -> f64, components: &[f64]) -> f64 {
        let value = |formula: &Formula| formula.value(lot, tool, components);
        match self {
            Formula::Number(number) => *number,
            Formula::Lot(measure) => lot(*measure),
            Formula::Tool(measure) => tool(*measure),
            Formula::Component(index) => components[*index],
            Formula::Negate(a) => -value(a),
            Formula::Binary(operation, operands) => operation.apply(value(&operands[0]), value(&operands[1])),
            Formula::Function(function, a) => function.apply(value(a)),
            Formula::If(parts) => {
                if is_true(value(&parts[0])) { value(&parts[1]) } else { value(&parts[2]) }
            }
        }
    }

    /// Calls `visit` with every formula this one reads.
    fn components(&mut self, visit: &mut impl FnMut(&mut usize)) {
        match self {
            Formula::Component(index) => visit(index),
            Formula::Number(_) | Formula::Lot(_) | Formula::Tool(_) => {}
            Formula::Negate(a) | Formula::Function(_, a) => a.components(visit),
            Formula::Binary(_, operands) => operands.iter_mut().for_each(|a| a.components(visit)),
            Formula::If(parts) => parts.iter_mut().for_each(|a| a.components(visit)),
        }
    }
}

/// Whether a condition holds: it is a number other than 0.
fn is_true(condition: f64) -> bool {
    !condition.is_nan() && condition != 0.0
}

/// A strategy as written: formulas named by `id`, read by name.
#[derive(Deserialize)]
struct Written {
    /// What the strategy is called; only checked to be text.
    #[serde(rename = "name")]
    _name: Option<String>,
    nodes: Vec<WrittenComponent>,
    keys: Vec<WrittenKey>,
    /// A lot measure or a formula: a lot for which it holds waits.
    #[serde(default)]
    hold: Option<String>,
}

#[derive(Deserialize)]
struct WrittenComponent {
    id: String,
    formula: String,
    /// Where the editor draws the formula; only checked to be a point.
    #[serde(rename = "at")]
    _at: Option<[f64; 2]>,
}

#[derive(Deserialize)]
struct WrittenKey {
    /// A lot measure or a formula.
    by: String,
    #[serde(default)]
    largest_first: bool,
}

/// A key of the start order: its value, negated for the largest first.
#[derive(Clone, Debug)]
struct Key {
    formula: Formula,
    largest_first: bool,
}

/// The sort keys of one lot, smallest first; a strategy with fewer keys
/// leaves the rest 0.
pub(crate) type Keys = [f64; MAX_KEYS];

/// A checked strategy, its formulas in evaluation order.
#[derive(Clone, Debug)]
pub struct Strategy {
    components: Vec<Formula>,
    keys: Vec<Key>,
    hold: Option<Formula>,
}

impl Strategy {
    /// Reads and checks a strategy written as JSON.
    pub fn from_json(json: &str) -> Result<Strategy> {
        let written: Written = serde_json::from_str(json).map_err(|error| Error::new(format!("strategy: {error}")))?;
        compile(&written).map_err(|error| Error::new(format!("strategy: {error}")))
    }

    /// Whether the strategy orders lots: without keys each tool group keeps
    /// the ranking its dataset gives it.
    pub fn orders(&self) -> bool {
        !self.keys.is_empty()
    }

    /// Whether the strategy holds lots back.
    pub fn holds(&self) -> bool {
        self.hold.is_some()
    }

    /// The keys of a lot whose measures `lot` gives, chosen by a tool whose
    /// measures `tool` gives, or `None` if the strategy holds the lot.
    pub(crate) fn keys(&self, lot: impl Fn(LotMeasure) -> f64, tool: impl Fn(ToolMeasure) -> f64) -> Option<Keys> {
        let mut values = [0.0; MAX_COMPONENTS];
        for (index, component) in self.components.iter().enumerate() {
            let value = component.value(&lot, &tool, &values[..index]);
            values[index] = value;
        }
        if self.hold.as_ref().is_some_and(|hold| is_true(hold.value(&lot, &tool, &values))) {
            return None;
        }
        let mut keys = [0.0; MAX_KEYS];
        for (value, key) in keys.iter_mut().zip(&self.keys) {
            let read = key.formula.value(&lot, &tool, &values);
            *value = if key.largest_first { -read } else { read };
        }
        Some(keys)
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

const FUNCTIONS: [&str; 7] = ["min", "max", "abs", "exp", "log", "floor", "if"];

fn compile(written: &Written) -> Result<Strategy> {
    let components = &written.nodes;
    if components.len() > MAX_COMPONENTS {
        return Err(Error::new(format!("a strategy has at most {MAX_COMPONENTS} formulas")));
    }
    if written.keys.len() > MAX_KEYS {
        return Err(Error::new(format!("a strategy has at most {MAX_KEYS} keys")));
    }
    let mut named: HashMap<&str, usize> = HashMap::new();
    for (index, component) in components.iter().enumerate() {
        let id = component.id.as_str();
        let problem = if !is_name(id) {
            "is not a name: letters, digits and _, not starting with a digit"
        } else if id.parse::<LotMeasure>().is_ok() || id.parse::<ToolMeasure>().is_ok() {
            "is the name of a measure"
        } else if FUNCTIONS.contains(&id) {
            "is the name of a function"
        } else if named.insert(id, index).is_some() {
            "names two formulas"
        } else {
            ""
        };
        if !problem.is_empty() {
            return Err(Error::new(format!("{id:?} {problem}")));
        }
    }
    let resolve = |name: &str| {
        name.parse().map(Formula::Lot).ok().or_else(|| name.parse().map(Formula::Tool).ok()).or_else(|| named.get(name).map(|&index| Formula::Component(index)))
    };

    let mut parsed = Vec::with_capacity(components.len());
    for component in components {
        let formula = Parser::parse(&component.formula, &resolve)
            .map_err(|problem| Error::new(format!("formula {:?}: {problem}", component.id)))?;
        parsed.push(formula);
    }
    // A key or the hold reads one value of each lot: a lot measure or a formula.
    let lot_value = |what: &str, name: &str| match resolve(name) {
        Some(Formula::Tool(_)) => Err(Error::new(format!("{what} reads the free tool, which is the same for every lot"))),
        Some(formula) => Ok(formula),
        None => Err(Error::new(format!("{what} reads {name:?}, which is no lot measure or formula"))),
    };
    let mut keys = Vec::with_capacity(written.keys.len());
    for (index, key) in written.keys.iter().enumerate() {
        let formula = lot_value(&format!("key {}", index + 1), &key.by)?;
        // Lots that tie on a key tie on it again, whichever way it sorts.
        if let Some(earlier) = written.keys[..index].iter().position(|earlier| earlier.by == key.by) {
            return Err(Error::new(format!("key {} orders by {:?}, as key {} does", index + 1, key.by, earlier + 1)));
        }
        keys.push(Key { formula, largest_first: key.largest_first });
    }
    let mut hold = written.hold.as_deref().map(|name| lot_value("the hold", name)).transpose()?;

    // Evaluation order: every formula after the formulas it reads.
    let order = evaluation_order(&mut parsed).map_err(|looped| Error::new(format!("formula {:?} reads its own result", components[looped].id)))?;
    let mut place = vec![0; parsed.len()];
    for (at, &index) in order.iter().enumerate() {
        place[index] = at;
    }
    let mut renumber = |formula: &mut Formula| formula.components(&mut |index| *index = place[*index]);
    let mut ordered: Vec<Option<Formula>> = parsed.into_iter().map(Some).collect();
    let mut components: Vec<Formula> = order.iter().map(|&index| ordered[index].take().expect("each formula once")).collect();
    components.iter_mut().for_each(&mut renumber);
    keys.iter_mut().for_each(|key| renumber(&mut key.formula));
    hold.iter_mut().for_each(&mut renumber);
    Ok(Strategy { components, keys, hold })
}

/// The formulas in an order in which each comes after those it reads, or the
/// formula that reads itself through others.
fn evaluation_order(formulas: &mut [Formula]) -> Result<Vec<usize>, usize> {
    let reads: Vec<Vec<usize>> = formulas
        .iter_mut()
        .map(|formula| {
            let mut read = Vec::new();
            formula.components(&mut |index| read.push(*index));
            read
        })
        .collect();
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Done,
    }
    fn visit(at: usize, reads: &[Vec<usize>], marks: &mut [Mark], order: &mut Vec<usize>) -> Result<(), usize> {
        match marks[at] {
            Mark::Done => return Ok(()),
            Mark::Open => return Err(at),
            Mark::New => marks[at] = Mark::Open,
        }
        for &read in &reads[at] {
            visit(read, reads, marks, order)?;
        }
        marks[at] = Mark::Done;
        order.push(at);
        Ok(())
    }
    let mut marks = vec![Mark::New; reads.len()];
    let mut order = Vec::with_capacity(reads.len());
    for at in 0..reads.len() {
        visit(at, &reads, &mut marks, &mut order)?;
    }
    Ok(order)
}

/// Whether `text` is a name: ASCII letters, digits and `_`, not starting with a digit.
fn is_name(text: &str) -> bool {
    text.chars().next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Reads a formula by recursive descent, lowest precedence first: a
/// comparison of sums of products of signed powers.
struct Parser<'a, R> {
    text: &'a str,
    /// The byte offset of the next character.
    at: usize,
    /// The formula a measure's or another formula's name stands for.
    resolve: &'a R,
}

type Parsed<T> = std::result::Result<T, String>;

impl<'a, R: Fn(&str) -> Option<Formula>> Parser<'a, R> {
    fn parse(text: &'a str, resolve: &'a R) -> Parsed<Formula> {
        if text.chars().count() > MAX_FORMULA {
            return Err(format!("longer than {MAX_FORMULA} characters"));
        }
        let mut parser = Parser { text, at: 0, resolve };
        let formula = parser.comparison()?;
        match parser.peek() {
            None => Ok(formula),
            Some(_) => Err(parser.unexpected()),
        }
    }

    /// The next character after spaces, which are skipped.
    fn peek(&mut self) -> Option<char> {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
        self.text[self.at..].chars().next()
    }

    /// Takes `token` if it comes next.
    fn take(&mut self, token: &str) -> bool {
        self.peek();
        let found = self.text[self.at..].starts_with(token);
        if found {
            self.at += token.len();
        }
        found
    }

    /// What is wrong at the next character: it cannot come there.
    fn unexpected(&mut self) -> String {
        match self.peek() {
            Some(found) => format!("unexpected {found:?} at character {}", self.text[..self.at].chars().count() + 1),
            None => "it ends too soon".to_owned(),
        }
    }

    fn comparison(&mut self) -> Parsed<Formula> {
        let a = self.sum()?;
        let comparisons = [
            ("<=", Comparison::LessOrEqual),
            (">=", Comparison::GreaterOrEqual),
            ("==", Comparison::Equal),
            ("<", Comparison::Less),
            (">", Comparison::Greater),
        ];
        match comparisons.into_iter().find(|(token, _)| self.take(token)) {
            Some((_, comparison)) => Ok(Formula::Binary(Binary::Compare(comparison), Box::new([a, self.sum()?]))),
            None => Ok(a),
        }
    }

    fn sum(&mut self) -> Parsed<Formula> {
        let mut a = self.product()?;
        loop {
            let operation = if self.take("+") {
                Binary::Add
            } else if self.take("-") {
                Binary::Subtract
            } else {
                return Ok(a);
            };
            a = Formula::Binary(operation, Box::new([a, self.product()?]));
        }
    }

    fn product(&mut self) -> Parsed<Formula> {
        let mut a = self.signed()?;
        loop {
            let operation = if self.take("*") {
                Binary::Multiply
            } else if self.take("/") {
                Binary::Divide
            } else {
                return Ok(a);
            };
            a = Formula::Binary(operation, Box::new([a, self.signed()?]));
        }
    }

    /// A power, or `-` before one: `-2^2` is −4.
    fn signed(&mut self) -> Parsed<Formula> {
        if self.take("-") { Ok(Formula::Negate(Box::new(self.signed()?))) } else { self.power() }
    }

    /// `a ^ b`, which reads `2^3^2` as `2^(3^2)` and `2^-1` as a half.
    fn power(&mut self) -> Parsed<Formula> {
        let a = self.atom()?;
        if self.take("^") { Ok(Formula::Binary(Binary::Power, Box::new([a, self.signed()?]))) } else { Ok(a) }
    }

    /// A number, a name, a function of its inputs or a formula in parentheses.
    fn atom(&mut self) -> Parsed<Formula> {
        let next = self.peek();
        let (text, start) = (self.text, self.at);
        // The characters from the start that `accepts` takes.
        let run = |accepts: fn(char) -> bool| {
            let rest = &text[start..];
            &rest[..rest.find(|c: char| !accepts(c)).unwrap_or(rest.len())]
        };
        match next {
            Some('(') => {
                self.at += 1;
                let formula = self.comparison()?;
                if self.take(")") { Ok(formula) } else { Err(self.unexpected()) }
            }
            Some(c) if c.is_ascii_digit() || c == '.' => {
                let mut end = start + run(|c| c.is_ascii_digit() || c == '.').len();
                // An exponent: e, maybe a sign, and digits.
                if let Some(digits) = text[end..].strip_prefix(['e', 'E']).map(|rest| rest.strip_prefix(['+', '-']).unwrap_or(rest)) {
                    let count = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
                    if count > 0 {
                        end = text.len() - digits.len() + count;
                    }
                }
                let number = &text[start..end];
                self.at = end;
                number.parse().map(Formula::Number).map_err(|_| format!("{number:?} is not a number"))
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let name = run(|c| c.is_ascii_alphanumeric() || c == '_');
                self.at = start + name.len();
                if self.take("(") {
                    self.call(name)
                } else {
                    (self.resolve)(name).ok_or_else(|| format!("{name:?} is no measure or formula"))
                }
            }
            _ => Err(self.unexpected()),
        }
    }

    /// The function `name` of the inputs that follow, up to the closing parenthesis.
    fn call(&mut self, name: &str) -> Parsed<Formula> {
        let mut inputs = vec![self.comparison()?];
        while self.take(",") {
            inputs.push(self.comparison()?);
        }
        if !self.take(")") {
            return Err(self.unexpected());
        }
        let count = inputs.len();
        let wrong = |expected: &str| Err(format!("{name} takes {expected}, not {count}"));
        let mut inputs = inputs.into_iter();
        let mut next = || inputs.next().expect("counted");
        match name {
            "min" | "max" if count >= 2 => {
                let operation = if name == "min" { Binary::Min } else { Binary::Max };
                let first = next();
                Ok((1..count).fold(first, |a, _| Formula::Binary(operation, Box::new([a, next()]))))
            }
            "min" | "max" => wrong("2 inputs or more"),
            "if" if count == 3 => Ok(Formula::If(Box::new([next(), next(), next()]))),
            "if" => wrong("3 inputs"),
            "abs" | "exp" | "log" | "floor" if count == 1 => {
                let function = match name {
                    "abs" => Function::Abs,
                    "exp" => Function::Exp,
                    "log" => Function::Log,
                    _ => Function::Floor,
                };
                Ok(Formula::Function(function, Box::new(next())))
            }
            "abs" | "exp" | "log" | "floor" => wrong("1 input"),
            _ => Err(format!("{name:?} is no function")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of a lot whose measures are their position in
    /// [`LotMeasure::ALL`] times 10: priority 10, wafers 20, …, chosen by a
    /// tool whose measures are their position times 100: queue_lots 100,
    /// setup_run 200, batching 300; `None` if the strategy holds the lot.
    fn evaluate(json: &str) -> Option<Keys> {
        fn place<T: PartialEq>(measures: &[T], measure: T) -> f64 {
            (measures.iter().position(|m| *m == measure).unwrap() + 1) as f64
        }
        let strategy = Strategy::from_json(json).unwrap();
        strategy.keys(|measure| 10.0 * place(LotMeasure::ALL, measure), |measure| 100.0 * place(ToolMeasure::ALL, measure))
    }

    fn keys(json: &str) -> Keys {
        evaluate(json).expect("a lot the strategy does not hold")
    }

    /// The value of `formula` for that lot and tool.
    fn value(formula: &str) -> f64 {
        let formula = serde_json::to_string(formula).unwrap();
        keys(&format!(r#"{{ "nodes": [{{ "id": "f", "formula": {formula} }}], "keys": [{{ "by": "f" }}] }}"#))[0]
    }

    fn error(json: &str) -> String {
        Strategy::from_json(json).unwrap_err().to_string()
    }

    fn formula_error(formula: &str) -> String {
        let formula = serde_json::to_string(formula).unwrap();
        error(&format!(r#"{{ "nodes": [{{ "id": "f", "formula": {formula} }}], "keys": [] }}"#))
    }

    #[test]
    fn formulas_follow_the_order_of_operations() {
        assert_eq!(value("1 + 2 * 3"), 7.0);
        assert_eq!(value("(1 + 2) * 3"), 9.0);
        assert_eq!(value("10 - 4 - 3"), 3.0);
        assert_eq!(value("24 / 4 / 2"), 3.0);
        assert_eq!(value("2 ^ 3 ^ 2"), 512.0);
        assert_eq!(value("-2 ^ 2"), -4.0);
        assert_eq!(value("2 ^ -1"), 0.5);
        assert_eq!(value("--3"), 3.0);
        assert_eq!(value("1 + 2 > 2"), 1.0);
        assert_eq!(value(" .5e1+1.5E+1 - 2e-1 "), 19.8);
    }

    #[test]
    fn formulas_read_measures_and_each_other_in_any_order() {
        // Written before the formula it reads: (priority − wafers) ÷ 2, then min and max.
        let json = r#"{
            "name": "Formulas",
            "nodes": [
                { "id": "half", "formula": "difference / 2", "at": [0, 0] },
                { "id": "difference", "formula": "priority - wafers" },
                { "id": "low", "formula": "min(half, due_hours)" },
                { "id": "high", "formula": "max(half, due_hours, work_left_hours)" }
            ],
            "keys": [{ "by": "half" }, { "by": "low" }, { "by": "high" }, { "by": "work_left_hours" }]
        }"#;
        assert_eq!(keys(json), [-5.0, -5.0, 90.0, 70.0]);
    }

    #[test]
    fn functions() {
        assert_eq!(value("abs(-2.5)"), 2.5);
        assert_eq!(value("floor(-2.5)"), -3.0);
        assert_eq!(value("exp(0) + log(1)"), 1.0);
        assert_eq!(value("2 ^ priority"), 1024.0);
        assert_eq!(value("log(0)"), f64::NEG_INFINITY);
        assert!(value("log(-1)").is_nan());
        assert_eq!(value("min(0 / 0, 3)"), 3.0);
        assert_eq!(value("max(2, 0 / 0)"), 2.0);
    }

    #[test]
    fn comparisons_give_one_or_zero_and_if_chooses_by_them() {
        let cases = [("<", [0.0, 0.0, 1.0]), ("<=", [0.0, 1.0, 1.0]), ("==", [0.0, 1.0, 0.0]), (">=", [1.0, 1.0, 0.0]), (">", [1.0, 0.0, 0.0])];
        for (comparison, expected) in cases {
            let results = [9.0, 10.0, 11.0].map(|b| value(&format!("priority {comparison} {b}")));
            assert_eq!(results, expected, "priority {comparison} 9, 10, 11");
        }
        assert_eq!(value("0 / 0 < 1"), 0.0);
        assert_eq!(value("if(priority > 5, wafers, 1)"), 20.0);
        assert_eq!(value("if(priority - 10, wafers, 1)"), 1.0);
        assert_eq!(value("if(0 / 0, wafers, 1)"), 1.0);
    }

    #[test]
    fn formulas_read_the_free_tool() {
        // 1 if more than 50 lots wait at the tool group, else 0, plus the setup run and batching: 1 + 200 + 300.
        assert_eq!(value("(queue_lots > 50) + setup_run + batching"), 501.0);
    }

    #[test]
    fn largest_first_keys_are_negated() {
        let json = r#"{ "nodes": [], "keys": [{ "by": "priority", "largest_first": true }, { "by": "wafers", "largest_first": false }] }"#;
        assert_eq!(keys(json), [-10.0, 20.0, 0.0, 0.0]);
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
        let strategy = |json| Strategy::from_json(json).unwrap();
        assert!(!strategy(r#"{ "nodes": [], "keys": [] }"#).orders());
        assert!(strategy(r#"{ "nodes": [], "keys": [{ "by": "priority" }] }"#).orders());
        let holding = strategy(r#"{ "nodes": [], "keys": [], "hold": "in_queue_time" }"#);
        assert!(!holding.orders() && holding.holds());
    }

    #[test]
    fn a_lot_waits_while_its_hold_is_a_number_other_than_zero() {
        // wafers is 20; the formula reads it, so its order is checked too.
        let hold = |formula: &str| {
            let formula = serde_json::to_string(formula).unwrap();
            evaluate(&format!(r#"{{ "nodes": [{{ "id": "h", "formula": {formula} }}], "keys": [{{ "by": "wafers" }}], "hold": "h" }}"#))
        };
        assert_eq!(hold("wafers > 25"), Some([20.0, 0.0, 0.0, 0.0]));
        assert_eq!(hold("0 / 0"), Some([20.0, 0.0, 0.0, 0.0]));
        assert_eq!(hold("wafers > 15"), None);
        assert_eq!(hold("-1"), None);
        assert_eq!(evaluate(r#"{ "nodes": [], "keys": [], "hold": "priority" }"#), None);
    }

    #[test]
    fn mistakes_in_formulas_are_named() {
        let cases = [
            ("due / 2", "strategy: formula \"f\": \"due\" is no measure or formula"),
            ("sqrt(2)", "strategy: formula \"f\": \"sqrt\" is no function"),
            ("exp(1, 2)", "strategy: formula \"f\": exp takes 1 input, not 2"),
            ("min(1)", "strategy: formula \"f\": min takes 2 inputs or more, not 1"),
            ("if(1, 2)", "strategy: formula \"f\": if takes 3 inputs, not 2"),
            ("(1 + 2", "strategy: formula \"f\": it ends too soon"),
            ("1 + * 2", "strategy: formula \"f\": unexpected '*' at character 5"),
            ("1 = 2", "strategy: formula \"f\": unexpected '=' at character 3"),
            ("1 < 2 < 3", "strategy: formula \"f\": unexpected '<' at character 7"),
            ("", "strategy: formula \"f\": it ends too soon"),
            ("1..2", "strategy: formula \"f\": \"1..2\" is not a number"),
            ("f + 1", "strategy: formula \"f\" reads its own result"),
        ];
        for (formula, message) in cases {
            assert_eq!(formula_error(formula), message, "{formula}");
        }
        assert_eq!(formula_error(&format!("1{}", "+1".repeat(250))), "strategy: formula \"f\": longer than 500 characters");
    }

    #[test]
    fn mistakes_in_the_strategy_are_named() {
        let cases = [
            (r#"{ "nodes": [], "keys": [{ "by": "queue_lots" }] }"#, "strategy: key 1 reads the free tool, which is the same for every lot"),
            (r#"{ "nodes": [], "keys": [{ "by": "x" }] }"#, "strategy: key 1 reads \"x\", which is no lot measure or formula"),
            (
                r#"{ "nodes": [], "keys": [{ "by": "wafers" }, { "by": "priority" }, { "by": "wafers", "largest_first": true }] }"#,
                "strategy: key 3 orders by \"wafers\", as key 1 does",
            ),
            (r#"{ "nodes": [], "keys": [], "hold": "setup_run" }"#, "strategy: the hold reads the free tool, which is the same for every lot"),
            (r#"{ "nodes": [], "keys": [], "hold": "x" }"#, "strategy: the hold reads \"x\", which is no lot measure or formula"),
            (
                r#"{ "nodes": [{ "id": "a", "formula": "1" }, { "id": "a", "formula": "2" }], "keys": [] }"#,
                "strategy: \"a\" names two formulas",
            ),
            (r#"{ "nodes": [{ "id": "wafers", "formula": "1" }], "keys": [] }"#, "strategy: \"wafers\" is the name of a measure"),
            (r#"{ "nodes": [{ "id": "max", "formula": "1" }], "keys": [] }"#, "strategy: \"max\" is the name of a function"),
            (
                r#"{ "nodes": [{ "id": "2x", "formula": "1" }], "keys": [] }"#,
                "strategy: \"2x\" is not a name: letters, digits and _, not starting with a digit",
            ),
            (
                r#"{ "nodes": [{ "id": "a", "formula": "b + 1" }, { "id": "b", "formula": "max(a, 1)" }], "keys": [] }"#,
                "strategy: formula \"a\" reads its own result",
            ),
        ];
        for (json, message) in cases {
            assert_eq!(error(json), message);
        }
        assert!(error(r#"{ "nodes": [{ "id": "a" }], "keys": [] }"#).contains("missing field `formula`"));
        assert!(error(r#"{ "keys": [] }"#).contains("missing field `nodes`"));
        assert!(error(r#"{ "name": 1, "nodes": [], "keys": [] }"#).contains("expected a string"));
        let misplaced = r#"{ "nodes": [{ "id": "a", "formula": "1", "at": "here" }], "keys": [] }"#;
        assert!(error(misplaced).contains("expected an array of length 2"));
        let many = format!(r#"{{ "nodes": [], "keys": [{}] }}"#, [r#"{ "by": "priority" }"#; MAX_KEYS + 1].join(","));
        assert_eq!(error(&many), "strategy: a strategy has at most 4 keys");
    }
}
