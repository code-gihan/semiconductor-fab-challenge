# Strategies and the ranking

A strategy decides which lot a free tool starts. It is built in the editor on the site, run on the
fab in the browser, and submitted to the ranking, where a GitHub Action scores it on a fixed
scenario.

## What a strategy does

When a tool of a tool group is free, every lot waiting at that tool group that the tool may take
goes through the strategy:

1. **Inputs: the waiting lot and the free tool.** The strategy reads the lot's measures and the
   tool's. The tool's are the same for every lot, so a formula reads them to choose the rule by the
   situation (`if(queue_lots > 20, …, …)`), and they are never a key themselves.
2. **Formulas** compute new values from measures, numbers and other formulas, each under a name.
3. **Output: the start order.** Up to four keys, each a lot measure or a formula, and each
   smallest first or largest first. The tool starts the lot that comes first by the first key;
   lots that tie go by the second key, and so on, and lots that tie on every key go in the order
   they arrived. A value that is not a number sorts last either way.
4. **The hold**, if the strategy has one: a lot measure or a formula. A lot waits while it is a
   number other than 0, even if the tool has nothing else to start; the tool then stays idle.

A strategy with no key leaves each tool group the lot ranking its SMT2020 dataset gives it, and
holds lots back only if it has a hold. Batching, dedication, minimum runs and setups work as before:
the strategy orders the lots and holds some back. One strategy applies to every tool group.

A held lot is looked at again whenever its tool group chooses again: when a tool there becomes
free, and when a lot arrives there, as then the idle tools that may take the new lot choose again,
one after another, until one finds nothing to start. Nothing else wakes it, neither the passing of
time nor a change at another tool group, so a hold such as `waiting_hours < 1` keeps a lot past its
hour until the next lot or free tool at its tool group. The fab is driven by its events, as a
dispatcher called by the MES is, and nothing polls.

### Measures

Of the waiting lot:

| Measure | Meaning |
| --- | --- |
| `priority` | 10 for a regular lot, 20 for a hot lot, 30 for a super hot lot |
| `wafers` | wafers in the lot |
| `waiting_hours` | hours since the lot arrived at the tool group |
| `age_hours` | hours since the lot was released: its cycle time so far |
| `setup_hours` | mean hours of setup the free tool needs before the lot; 0 if none |
| `process_hours` | raw processing hours of the lot's step |
| `work_left_hours` | raw processing hours from the lot's step to the end of its route |
| `steps_left` | steps from the lot's step to the end of its route, its step included |
| `due_hours` | hours until the due date; negative once the lot is late |
| `in_queue_time` | 1 inside a critical queue time segment, 0 outside |
| `queue_time_left_hours` | hours until the segment's last step must start; negative once violated, infinite outside a segment |
| `queue_time_work_hours` | raw processing hours from the lot's step through the segment's last step; 0 outside a segment |
| `next_queue_per_tool` | lots waiting at the tool group of the lot's next step, per tool there; 0 at the last step |
| `segment_queue_per_tool` | if the lot's step opens a critical queue time segment: over the tool groups of the segment's later steps, the most lots waiting there inside a segment, per tool there; else 0 |

Of the free tool:

| Measure | Meaning |
| --- | --- |
| `queue_lots` | lots waiting at the tool group, whether the tool may take them or not |
| `setup_run` | lots the tool has started since its last setup |
| `batching` | 1 at a tool group that processes batches, 0 elsewhere |

The last two read other tool groups. The tool groups keep one count of the lots waiting at each of
them, as the MES database of a fab does (`Floor` in
[`model/floor.rs`](../crates/smt2020/src/model/floor.rs)): a tool group counts a lot in when it
arrives and out when a tool starts it, so the count is the queue in front of the tools, without the
lots being processed. `segment_queue_per_tool` is what the stopping strategy of the CQT study (Kopp,
Hassoun, Kalir and Mönch, WSC 2020) looks at: it holds lots before a segment while the segment's
tool groups are loaded. As a hold, `(segment_queue_per_tool > 1) * (in_queue_time == 0)` keeps a lot
at the first step of a segment while more than one lot per tool waits at one of the segment's later
tool groups, unless the lot is already inside a segment, whose clock runs.

### Formulas

A formula is written as in a spreadsheet, with the names of measures and of other formulas:
`due_hours / work_left_hours`, or `priority / process_hours * exp(max(slack, 0) / -72)`.

| Written | Value |
| --- | --- |
| `a + b`, `a - b`, `a * b`, `a / b` | the sum, difference, product, quotient |
| `a ^ b` | a to the power b |
| `a < b`, `a <= b`, `a == b`, `a >= b`, `a > b` | 1 if it holds, else 0; a comparison with a value that is not a number does not hold |
| `min(a, b, …)`, `max(a, b, …)` | the smallest, the largest; an input that is not a number is passed over |
| `abs(a)`, `floor(a)` | \|a\|; a rounded down to a whole number |
| `exp(a)`, `log(a)` | e to the power a; the natural logarithm of a, −∞ at 0 and not a number below |
| `if(c, then, else)` | then if c is a number other than 0, else else |

Powers bind tightest and run right to left (`2 ^ 3 ^ 2` is 2⁹), then signs (`-2 ^ 2` is −4), then
`*` and `/`, then `+` and `-`, and the comparisons last, so `a - b > 0` compares the difference.
A number is written as `72`, `0.5` or `1e-3`.

A strategy gives the same order in the browser and in the ranking run. Arithmetic, minimum,
maximum, comparison, `abs` and `floor` are exact in IEEE 754. `exp`, `log` and `power` are not, and
the platforms' own math libraries differ in the last bit, so the engine takes them from the
[`libm`](https://crates.io/crates/libm) crate: the same Rust code natively and in WebAssembly.

## The format

A strategy is JSON. The editor writes it, the ranking reads it from the submitted issue, and the
engine checks it (`Strategy::from_json` in
[`crates/smt2020/src/strategy.rs`](../crates/smt2020/src/strategy.rs)).

```json
{
  "name": "Hot lots first, then the critical ratio, segments stopped",
  "nodes": [
    { "id": "cr", "formula": "due_hours / work_left_hours", "at": [328, 24] },
    { "id": "full", "formula": "(segment_queue_per_tool > 1) * (in_queue_time == 0)", "at": [328, 168] }
  ],
  "keys": [{ "by": "priority", "largest_first": true }, { "by": "cr" }],
  "hold": "full"
}
```

- `nodes` are the formulas: an `id`, the name other formulas, the keys and the hold read them by,
  and the `formula`. `at` is where the editor draws it.
- `keys` are the start order's keys, first first: the name of a lot measure or a formula, with
  `"largest_first": true` to put the largest value first.
- `hold`, if given, is the name of a lot measure or a formula: a lot waits while it is not 0.

A strategy is refused, with the reason, if it has more than 32 formulas or 4 keys, a formula
longer than 500 characters or one that cannot be read, an `id` that is a measure's or a function's
name or names two formulas, a name that is no measure or formula, a formula that reads its own
result through others, a key or a hold that is a measure of the free tool, which is the same for
every lot, or a key that repeats an earlier key, by which lots that tie would tie again.

The templates in the editor are the SMT2020 rules, hot lots first, the critical ratio, the
queue-time critical ratio of the CQT study, the same with a stop after the study's stopping
strategy as a hold, and the apparent tardiness cost. Written as formulas, the queue-time critical ratio orders lots exactly as
the engine's own `queue_time_critical_ratio` ranking does: over a year of dataset 1 both give the
same week-by-week results.

The apparent tardiness cost (Vepsalainen and Morton, 1987) weighs a lot by its priority over its
processing time, `w / p`, and discounts it by its slack, `exp(−max(slack, 0) / K)`, with the
look-ahead `K` fixed at 72 hours; the largest cost goes first. On its own it ignores setups: over
26 weeks of dataset 1 the fab completes only about half as many lots as under the SMT2020 rules.
So the template sorts by `setup_hours` first and by the cost among lots
of equal setup. That keeps the fab flowing for months, but over the four ranked years its mean
cycle time still drifts past the limit (below): a starting point to experiment from, with `K`, a
setup term or a rule by the length of the queue.

## The editor

[`web/src/strategy`](../web/src/strategy) holds the format and its edits (`strategy.ts`), the
words for each part (`parts.ts`), the templates, and the editor:

- `canvas.ts` draws the strategy with JointJS (`@joint/core`): the waiting lot and the free tool on
  the left, one dot per measure; the start order on the right, one dot per key, one more to add a
  key and one for the hold; the formulas between, each with its name and its formula. A dashed wire
  runs from every name a formula reads to the formula; it is drawn from the formula and has nothing
  to do. Dragging a measure or a formula onto a key sorts by it, the smallest first, and onto Hold
  holds lots by it; clicking a key turns its order, and pointing at the wire of a key or the hold
  shows a button that cuts it. These wires go round the formulas. What the engine refuses, such as
  a free tool's measure or a key that repeats another, is not taken, and the editor says why.
  Formulas move by dragging, and one dropped on another moves on below it. The drawing grows to
  hold them: the start order stays right of every formula, and there is always room below the
  lowest. Past the width of its container the drawing shrinks, and below three quarters of its
  size it scrolls.
- `StrategyEditor.tsx` writes formulas in place. Double-clicking the canvas, or **Add formula**,
  opens a field for a new one, `name = formula`; double-clicking a formula, or Enter on the one
  chosen, opens it. While it is open, clicking a measure or a formula puts its name in at the
  cursor. Enter keeps it once the engine takes the strategy with it, and shows the engine's reason
  if not; Esc lets it go. A formula renamed is renamed where it is read and sorted by. On the
  canvas, Delete removes the chosen formula (not while another reads it), Ctrl+Z and Ctrl+Y (or
  Ctrl+Shift+Z) undo and redo the last hundred changes (`history.ts`), and Ctrl+C and Ctrl+V copy
  the chosen formula as `name = formula` and paste one under a name of its own.
- `layout.ts` places the formulas: a new one at the first free place down the first column, so
  that the drawing grows in height and keeps its scale, and those of a strategy opened without
  places (pasted JSON, or a ranked strategy written by hand) in columns by depth, so that wires run
  left to right.
- `StrategyJson.tsx` shows the strategy as JSON, to copy and keep or share. A strategy pasted there
  opens once the engine takes it.

`check.ts` asks the engine's WebAssembly `checkStrategy` about every formula written or pasted,
every change on the canvas and every strategy opened, so the editor refuses what the ranking would
refuse, with the same reason;
the editor shows once the engine is loaded, so the check is at once. The strategy is React state of the page. The canvas only shows it: every change made
on the canvas goes back as an edit, and the strategy that results is drawn again. The fab runs
again whenever the rule changes: moving a formula or naming the strategy changes no lot's place and
runs nothing. A change during a run stops it by ending its worker. The editor loads apart from the
page, as it brings JointJS. The canvas is released with the editor (`paper.remove()`), and its size
follows its container through a `ResizeObserver`; nothing polls.

## The ranking

Every strategy is ranked on one scenario: dataset 1 (`HVLM_Model`) for 208 weeks, run once with
each of the seeds 1 to 5. The first 52 weeks are a warm-up; the 156 weeks after them are scored. A
strategy's score is the mean of its five runs; the ranking shows the standard deviation of the
violations over them beside it, so a difference smaller than that is read as the noise it may be.
The five runs are kept in the entry.

The fab has to keep flowing. A strategy that ignores setups or favours some lots for too long
costs the tools capacity: lots arrive faster than the fab finishes them, and they pile up. Such a
fab completes fewer queue time segments, so its share of violated ones can look good while hardly
a lot is on time. Lots are released at a fixed rate, so by Little's law the mean number of lots in
the fab, the mean WIP, is that rate times the mean time a lot stays in the fab, and it counts the
lots that never finish, which the mean cycle time of the lots that finish leaves out: a strategy
that stopped part_3 for good kept that cycle time at 21.4 days with seed 1, while the fab held
27,196 lots on average. The limit is 1.2 times the mean WIP of the SMT2020 rules on the scenario,
2,360.6 lots over the five seeds: 2,833 lots (`Scenario::ranked` in
[`crates/ranking`](../crates/ranking); an ignored test runs the rules again to check it).

1. Strategies whose mean WIP stays within the limit rank first: by fewer critical queue time
   segments violated, in percent of those counted, then by the lower mean WIP.
2. The others follow, the lowest mean WIP first, then by fewer violations.
3. Ties go to the earlier submission.

A segment counts once its last step starts processing, violated if that is past its deadline. One
still open past its deadline when the run ends counts as violated too, by the time since its
deadline. Until 2026-12-19 it did not, and holding every late lot for good hid the violations: it
scored 0.06 % within the old limit on the cycle time; counted, it scores 3.68 % with 29,282 lots in
the fab. The scores below were taken again.

Each author keeps their best entry.

| Strategy | Queue times violated | Mean WIP | Mean cycle time | On time | Rank |
| --- | --- | --- | --- | --- | --- |
| Queue-time critical ratio with a stop | 6.31 % ± 0.05 | 2,364 lots | 41.3 days | 78.5 % | 1 |
| Queue-time critical ratio | 7.05 % ± 0.15 | 2,364 lots | 41.3 days | 78.6 % | 2 |
| SMT2020 rules | 16.10 % ± 0.45 | 2,361 lots | 41.3 days | 63.1 % | 3 |
| Apparent tardiness cost | 13.03 % ± 0.26 | 3,069 lots | 53.6 days | 0.3 % | 4, over the limit |
| Hot lots first, then first come | 12.14 % ± 0.33 | 4,324 lots | 75.0 days | 1.7 % | 5, over the limit |
| Queue-time slack (hot lots, then `queue_time_left_hours` − `queue_time_work_hours`) | 5.58 % ± 0.20 | 4,399 lots | 76.2 days | 1.6 % | 6, over the limit |
| Critical ratio | 2.62 % ± 0.03 | 11,727 lots | 195.0 days | 3.0 % | 7, over the limit |

The templates and one more strategy, scored as the Action scores them. Ranked by violations alone,
the critical ratio, whose fab clogs, would come first. The stop, a hold at the first step of a
segment while the segment's tool groups have more than one lot per tool waiting, takes a tenth of
the violations off the queue-time critical ratio with the same WIP; a threshold of 2 gives
6.33 % ± 0.23.

### Scoring on a computer

The ranking tool scores a strategy file exactly as the Action does, with the same engine, scenario,
seeds and measures, so a strategy written or tuned by a program is scored as it would rank:

```sh
cargo run --release -p ranking -- evaluate strategy.json
```

It prints the scenario, whether the fab keeps flowing, the score and every run as JSON:

```json
{
  "scenario": { "dataset": "HVLM_Model", "days": 1456, "warmupDays": 364, "seeds": [1, 2, 3, 4, 5], "wipLimitLots": 2833 },
  "flows": true,
  "queueTimeViolatedPercent": 7.046786335700493,
  "queueTimeViolatedSd": 0.15017019809508092,
  "queueTimes": 10303986,
  "wipMeanLots": 2363.697335768031,
  "cycleTimeDays": 41.325337479795834,
  "onTimePercent": 78.62842191050885,
  "runs": [{ "seed": 1, "queueTimeViolatedPercent": 6.853113338290886, "queueTimes": 2061501, "wipMeanLots": 2369.1553740009413, "cycleTimeDays": 41.41534224293451, "onTimePercent": 76.5120742043819 }, …]
}
```

A strategy the ranking would refuse is refused with the same reason, and the exit status is not 0.
To enter the ranking, the strategy is still submitted (below): the Action runs it again, so a score
in the ranking is never one sent in.

### Submitting

The site's **Submit** button opens the repository's "Strategy" issue form
([`.github/ISSUE_TEMPLATE/strategy.yml`](../.github/ISSUE_TEMPLATE/strategy.yml)) with the strategy
in the editor filled in. Submitting needs a GitHub account; editing the issue ranks it again.

### The Action

[`.github/workflows/rank.yml`](../.github/workflows/rank.yml) runs on every issue opened or edited
with the `strategy` label. It runs the ranking tool ([`crates/ranking`](../crates/ranking)), which
carries dataset 1 as the site's engine does, in two steps:

```sh
ranking score issue.json entry.json              # runs the strategy, writes its entry
ranking enter entry.json leaderboard.json        # enters it, prints the answer
```

`score` reads the issue as `gh issue view --json number,author,body,updatedAt` gives it and takes
the first fenced code block of its body; a strategy it cannot rank gets the reason as the answer.
`enter` is quick, so when another run published the leaderboard first, the Action reads it again,
enters the entry again and publishes, instead of the runs waiting for each other. It then answers
in the issue and closes it.

The leaderboard is `leaderboard.json` on the `leaderboard` branch, which only the Action writes. The
site reads it once when the page opens, from
`https://raw.githubusercontent.com/code-gihan/semiconductor-fab-challenge/leaderboard/leaderboard.json`,
which GitHub serves to any site and caches for five minutes. Each entry keeps the strategy as
submitted, so anyone can open it in the editor.

Scoring one strategy runs its five seeds at once and takes about three minutes on an i7-10700 (8
cores); a fab that clogs holds more lots and takes longer.

## Experiments

A strategy file runs natively too, for a sweep over a parameter such as the look-ahead `K` of the
apparent tardiness cost: save the JSON from the editor and give it to the run example with the
folder of dataset 1 (the arguments after the folder are days, warm-up days and the seed; see
[`devs-smt2020.md`](devs-smt2020.md)).

```sh
cargo run --release -p smt2020 --example run -- crates/smt2020/data 182 91 1 atc.json
```

It prints the same weekly figures the site shows. Natively and in the browser a strategy gives the
same results, so a finding from a sweep holds on the site and in the ranking.
