# Strategies and the ranking

A strategy decides which lot a free tool starts. It is built in the editor on the site, run on the
fab in the browser, and submitted to the ranking, where a GitHub Action scores it on a fixed
scenario.

## What a strategy does

When a tool of a tool group is free, every lot waiting at that tool group that the tool may take
goes through the strategy:

1. **Inputs: the waiting lot and the free tool.** The strategy reads the lot's measures and the
   tool's. The tool's are the same for every lot, so they choose the rule by the situation (an
   `if` on the queue's length, say) and are never a key themselves.
2. **Components** compute new values from measures, numbers and other components.
3. **Output: the start order.** Up to four keys, each a lot measure or a component, and each
   smallest first or largest first. The tool starts the lot that comes first by the first key;
   lots that tie go by the second key, and so on, and lots that tie on every key go in the order
   they arrived. A value that is not a number sorts last either way.

A strategy with no key leaves each tool group the lot ranking its SMT2020 dataset gives it. Batching,
dedication, minimum runs and setups work as before: the strategy only orders the lots. One strategy
applies to every tool group.

### Measures

Of the waiting lot, `{ "lot": measure }`:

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

Of the free tool, `{ "tool": measure }`:

| Measure | Meaning |
| --- | --- |
| `queue_lots` | lots waiting at the tool group, whether the tool may take them or not |
| `setup_run` | lots the tool has started since its last setup |
| `batching` | 1 at a tool group that processes batches, 0 elsewhere |

A strategy sees only its own tool group: in the DEVS model a tool group knows nothing of the queues
of the others, so a measure such as the queue at the lot's next step is not offered.

### Components

| `op` | Inputs | Value |
| --- | --- | --- |
| `add` | A, B | A + B |
| `subtract` | A, B | A − B |
| `multiply` | A, B | A × B |
| `divide` | A, B | A ÷ B |
| `power` | A, B | A to the power B |
| `min` | A, B | the smaller; an input that is not a number gives the other |
| `max` | A, B | the larger; an input that is not a number gives the other |
| `abs` | A | \|A\| |
| `exp` | A | e to the power A |
| `log` | A | the natural logarithm of A: −∞ at 0, not a number below |
| `floor` | A | A rounded down to a whole number |
| `if` | A, B, Then, Else | Then if `A compare B` holds, else Else; `compare` is `less`, `less_or_equal`, `equal`, `greater_or_equal` or `greater`, and a comparison with a value that is not a number does not hold |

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
  "name": "Critical ratio",
  "nodes": [
    { "id": "hot", "op": "multiply", "in": [{ "lot": "priority" }, { "value": -1 }], "at": [232, 24] },
    { "id": "cr", "op": "divide", "in": [{ "lot": "due_hours" }, { "lot": "work_left_hours" }], "at": [232, 168] }
  ],
  "keys": [{ "node": "hot" }, { "node": "cr" }]
}
```

The same order with the hot lots put first by the largest priority instead:
`"keys": [{ "lot": "priority", "largest_first": true }, { "node": "cr" }]`.

- `nodes` are the components: an `id` of their own, the `op`, `compare` for an `if`, and `in`, one
  source for each input. `at` is where the editor draws the component.
- A source is `{ "lot": measure }`, `{ "tool": measure }`, `{ "node": id }` or
  `{ "value": number }`.
- `keys` are the start order's keys, first first: a lot measure or a component, with
  `"largest_first": true` to put the largest value first. A key may not be a fixed number or a
  measure of the free tool, which are the same for every lot.

A strategy is refused, with the reason, if it has more than 32 components or 4 keys, two
components with one `id`, a component with the wrong number of inputs, a reference to a component
that does not exist, or a component that reads its own result through others.

The templates in the editor are the SMT2020 rules, hot lots first, the critical ratio, the
queue-time critical ratio of the CQT study, and the apparent tardiness cost. Built from components,
the queue-time critical ratio orders lots exactly as the engine's own `queue_time_critical_ratio`
ranking does: over a year of dataset 1 both give the same week-by-week results.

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
  the left, one output dot per measure; the start order on the right, one input dot per key and one
  more to add a key, each labelled with its order; the components between. Dragging from an output
  dot to an input dot wires them; a wire that would make a component read its own result, or a key
  read the free tool, is refused. Pointing at a wire shows a button that cuts it. Components move
  by dragging, and the drawing grows to hold them: the start order stays right of every component,
  and there is always room below the lowest. Past the width of its container the drawing shrinks,
  and below three quarters of its size it scrolls.
- `layout.ts` places the components: a new one at the first free place of a grid, and those of a
  strategy opened without places (pasted JSON, or a ranked strategy written by hand) in columns by
  depth, so that wires run left to right.
- `Inspector.tsx` shows the part selected on the canvas or in its own list: what each measure
  means, the keys of the start order with their order, or a component's name, comparison and
  inputs, each a measure, a component or a number. Everything the canvas does can be done here from
  the keyboard.
- `StrategyJson.tsx` shows the strategy as JSON, to copy and keep or share. A strategy pasted there
  opens once the engine takes it: `check.ts` asks the engine's WebAssembly `checkStrategy`, so the
  editor refuses what the ranking would refuse, with the same reason.

The strategy is React state of the page. The canvas only shows it: every change made on the
canvas goes back as an edit, and the strategy that results is drawn again. The editor loads apart
from the page, as it brings JointJS. The canvas is released with the editor (`paper.remove()`), and
its size follows its container through a `ResizeObserver`; nothing polls.

## The ranking

Every strategy is ranked on one scenario: dataset 1 (`HVLM_Model`) for 208 weeks with seed 1. The
first 52 weeks are a warm-up; the 156 weeks after them are scored.

The fab has to keep flowing. A strategy that ignores setups or favours some lots for too long
costs the tools capacity: lots arrive faster than the fab finishes them, and the mean cycle time
grows without end. Such a fab completes fewer queue time segments, so its share of violated ones
can look good while hardly a lot is on time. The limit is 1.2 times the mean cycle time of the
SMT2020 rules on the scenario, 41.935 days: 50.32 days (`Scenario::ranked` in
[`crates/ranking`](../crates/ranking); an ignored test runs the rules again to check it).

1. Strategies whose mean cycle time stays within the limit rank first: by fewer critical queue
   time segments violated, in percent of those completed, then by the shorter mean cycle time.
2. The others follow, the shortest mean cycle time first, then by fewer violations.
3. Ties go to the earlier submission.

Each author keeps their best entry.

| Strategy | Queue times violated | Mean cycle time | On time | Rank |
| --- | --- | --- | --- | --- |
| Queue-time critical ratio | 6.85 % | 41.4 days | 76.5 % | 1 |
| SMT2020 rules | 16.31 % | 41.9 days | 49.2 % | 2 |
| Apparent tardiness cost | 12.80 % | 52.4 days | 0.3 % | 3, over the limit |
| Hot lots first, then first come | 12.09 % | 75.8 days | 1.7 % | 4, over the limit |
| Queue-time slack (hot lots, then `queue_time_left_hours` − `queue_time_work_hours`) | 5.47 % | 76.8 days | 1.6 % | 5, over the limit |
| Critical ratio | 2.65 % | 196.4 days | 3.0 % | 6, over the limit |

The templates and one more strategy, scored as the Action scores them. Ranked by violations alone,
the critical ratio, whose fab clogs, would come first.

### Submitting

The site's **Submit** button opens the repository's "Strategy" issue form
([`.github/ISSUE_TEMPLATE/strategy.yml`](../.github/ISSUE_TEMPLATE/strategy.yml)) with the strategy
in the editor filled in. Submitting needs a GitHub account; editing the issue ranks it again.

### The Action

[`.github/workflows/rank.yml`](../.github/workflows/rank.yml) runs on every issue opened or edited
with the `strategy` label. It downloads the SMT2020 data from its publisher (kept between runs in
the Actions cache, never in the repository) and runs the ranking tool
([`crates/ranking`](../crates/ranking)) in two steps:

```sh
ranking score "<AutoSched/dataset 1>" issue.json entry.json   # runs the strategy, writes its entry
ranking enter entry.json leaderboard.json                     # enters it, prints the answer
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

Scoring one strategy takes about two minutes on an i7-10700; five at once take four.

## Experiments

A strategy file runs natively too, for a sweep over a parameter such as the look-ahead `K` of the
apparent tardiness cost: save the JSON from the editor and give it to the run example (the
arguments after the folder are days, warm-up days and the seed; see
[`devs-smt2020.md`](devs-smt2020.md)).

```sh
cargo run --release -p smt2020 --example run -- "<AutoSched/dataset 1>" 182 91 1 atc.json
```

It prints the same weekly figures the site shows. Natively and in the browser a strategy gives the
same results, so a finding from a sweep holds on the site and in the ranking.
