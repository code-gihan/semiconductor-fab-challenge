# DEVS on des-engine, and the SMT2020 fab

Two crates sit on top of [des-engine](sharpsim-port.md), which they leave unchanged:

- [`crates/devs`](../crates/devs): classic DEVS (Discrete Event System Specification) models,
  driven by the engine's clock and pending event set.
- [`crates/smt2020`](../crates/smt2020): the SMT2020 semiconductor fab (Kopp, Hassoun, Kalir and
  Mönch, 2020) as DEVS models.

[`crates/sim-wasm`](../crates/sim-wasm) exposes the fab to the web app, which runs it in a Web
Worker in the "Run the fab" section of the site.

## devs

A model is built from atomic models connected inside coupled models, possibly nested:

| DEVS | devs |
| --- | --- |
| Atomic model `<X, Y, S, δext, δint, λ, ta>` | `trait Atomic<M>`: `external_transition`, `internal_transition`, `output`, `time_advance` |
| `ta = ∞` (passive) | `time_advance` returns `None` |
| Coupled model `<X, Y, D, {M_d}, EIC, EOC, IC>` | `Coupled<M>`: `add_atomic`, `add_coupled`, `couple_input` (EIC), `couple_output` (EOC), `couple` (IC) |
| Ports | `Port` (a `u32`); the messages of one simulation share one type `M`, usually an enum |
| Root coordinator | `Simulator<M, O>`, run once: `run(end, warm_up)` returns `Finished<M, O>` |

### How it runs on the engine

`Simulator::new` flattens the coupled hierarchy once into a network: the atomic models and, for
each output port, the input ports its messages reach. Each atomic model then owns at most one
engine event, its next internal transition at `tN = tL + ta`:

1. The event fires: the model's `output` (λ) is collected, then its `internal_transition` (δint).
2. Each message goes to its receivers' `external_transition` (δext) with the time elapsed since
   their last transition.
3. Every model that changed is rescheduled. If its new `tN` equals its scheduled event's time, the
   event stays; otherwise the event is cancelled and a new one scheduled. A passive model has none.

Simultaneous events run in the order they were scheduled, as in des-engine. The network lives in an
`Rc<RefCell<…>>` that the events share; nothing points back at the events, so there is no
reference cycle and everything is dropped with the simulation.

The engine's `History` reports become `Observer` calls: `warm_up_ended` once at the end of a
non-zero warm-up, and `week_passed` every simulated week after it, both with the network to read
the models from (`Network::models::<T>()`).

### Tests

`cargo test -p devs` checks hand-computed trajectories: a generator–processor–transducer network,
an input that arrives at a model about to fire, an event moved to a later time, and the observer's
warm-up and weekly calls.

## smt2020

### Models

| Model | Role |
| --- | --- |
| `Release` | releases the lots of each order on its schedule, and the initial WIP |
| `Mes` | sends each lot to the tool group of its next step; rework, sampling, queue-time windows |
| `Transport` | carries lots between locations with the dataset's travel times |
| `ToolGroup` | the queue and the dispatcher: ranks the waiting lots and offers them to idle tools |
| `Equipment` | one tool: setups, batching, cascading, load and unload, breakdowns and maintenance |
| `Transducer` | lot and queue-time statistics |

Random streams are xoshiro256++, one per model, all seeded from `Config::seed`, so a run is
reproducible.

### Data

Dataset 1 (`HVLM_Model`, high volume and low mix) is part of the crate: the files of its AutoSched
model that the parser reads, as FernUniversität in Hagen publishes them, are in
[`crates/smt2020/data/HVLM_Model.asd`](../crates/smt2020/data/HVLM_Model.asd) and built into the
engine. The site and the ranking both run it, from the same bytes:

```rust
let dataset = Dataset::hvlm()?;
```

Another dataset is read from an AutoSched model folder (`options.def` and the files it lists):

```rust
let dataset = Dataset::load("data/SMT2020/AutoSched/dataset 2")?;
```

Hosts without a file system pass a reader instead: `Dataset::from_reader(name, |file| …)` is asked
for each file the model uses, and only those are read.

A dataset keeps only what the model needs, not the input tables it was built from.
`Tables::load(path)` reads the tables alone, to edit them before `Dataset::from_tables` builds a
dataset from them.

### Running

```sh
cargo run --release -p smt2020 --example run -- "<AutoSched model folder>" <days> [<warm-up days> [<seed> [<strategy file>]]]
```

`Simulation::new(&dataset, &config, on_week)` builds the fab; `run(end)` returns a `Run` whose
`report(Report::…)` gives the fab, product, priority, tool group, area, tool, queue-time and
step flow-factor reports as tables. `Config::ranks` replaces every tool group's lot ranking with
one list of criteria (`priority`, `least_setup`, `fifo`, `critical_ratio`,
`queue_time_critical_ratio`, `queue_time_slack`), applied in order. `Config::strategy` replaces it
with a strategy of named formulas instead ([`strategy.md`](strategy.md)).

### Tests

`cargo test -p smt2020` runs the mechanism tests on small hand-computable fabs and checks dataset 1
against the published model description. The tests of the other datasets, and of loading a model
folder, are ignored by default; they read the data from the folder `SMT2020_DATA` names (by default
`data/SMT2020`, which git ignores):

```sh
SMT2020_DATA="<folder with AutoSched/dataset 1..4>" cargo test --release -p smt2020 -- --ignored
```

### Check against an earlier implementation

Dataset 1, 90 days, no warm-up, seeds 1 to 4: this port, then an earlier Rust implementation of
the same model on its own DEVS kernel. The two differ only in how they break ties between
simultaneous events.

| Seed | Completed lots | Mean cycle time (days) | part_3 queue times violated |
| --- | --- | --- | --- |
| 1 | 5177 / 5223 | 29.14 / 29.36 | 15.47% / 16.84% |
| 2 | 5263 / 5240 | 29.96 / 30.11 | 16.46% / 16.93% |
| 3 | 5226 / 5256 | 29.91 / 29.90 | 16.53% / 16.03% |
| 4 | 5096 / 5088 | 29.15 / 29.16 | 16.26% / 16.36% |

Native, the 90 days take about 6.3 s for 26.7 million DEVS transitions.

### The full SMT2020 cycle

The published AutoSched results cover 1,460 days: one year of warm-up, then three years measured.
Seed 1, SMT2020 rules, on an Intel i7-10700 (2.9 GHz) under Windows 11; native is the `run`
example, Chrome the WebAssembly build in a worker:

| Dataset | DEVS transitions | Native | Chrome | Native peak memory | WebAssembly memory |
| --- | --- | --- | --- | --- | --- |
| 1 HVLM | 435.6 million | 107 s | 134 s | 12 MiB | 9 MiB |
| 2 LVHM | 376.6 million | 101 s | 130 s | 83 MiB | 77 MiB |
| 3 HVLM_E | 490.3 million | 123 s | 157 s | 50 MiB | 56 MiB |
| 4 LVHM_E | 477.0 million | 143 s | 186 s | 94 MiB | 86 MiB |

- Native peak memory is the process's peak private bytes. WebAssembly memory only grows, so its
  size is the run's peak.
- Both builds give the same transitions and the same reports to the last digit, so any run made in
  a browser can be repeated elsewhere.
- Loading the model sets the memory peak, not the run. The low-volume, high-mix datasets list
  about 200,000 lot releases. After loading, dataset 4 holds 13 MiB and its run 24 MiB.
- Choosing another model on the site keeps the loaded one until the new one has loaded. With
  dataset 4 both are held for a moment and memory reaches 112 MiB.
- The fab reports agree with the earlier implementation's comparison with AutoSched. On-time
  delivery follows cycle time: it is 49 % (dataset 1) and 33 % (dataset 3) where the cycle time is
  longer than AutoSched's, and 97 % and 92 % for datasets 2 and 4.

## In the browser

`sim-wasm` exports `FabDataset.hvlm()` and `runFab(dataset, days, warmupDays, seed, strategy,
onWeek)`, where `strategy` is the strategy's JSON. The worker ([`web/src/engine/fab.worker.ts`](../web/src/engine/fab.worker.ts)):

- builds dataset 1 once as it starts, from the data the engine carries, and keeps it in WebAssembly
  memory for its life;
- posts each simulated week as it passes (`onWeek`), then the reports as plain objects of typed
  arrays, which need no freeing.

Everything is driven by events: worker messages, input events, and a `ResizeObserver` for the
chart's width. There is no polling and no timer.

Measured on dataset 1, 13 weeks (27.1 million transitions): about 8.7 s, and 8 MB of WebAssembly
memory that stayed the same over repeated runs. The full cycle is measured
above.

### End-to-end tests

[`web/e2e`](../web/e2e) holds Playwright tests that drive the site in the installed Chrome. They
cover the first screen, the engine benchmark, the strategy editor (templates, formulas written in
place with names clicked in, keys dragged and turned, the shortcuts, refused formulas and keys, JSON),
submitting and opening ranked strategies, the ranking read from the repository, and the fab that
runs again with every change and repeats its results.

```sh
cd web
npm run e2e                                                    # the deployed site
E2E_BASE_URL=http://localhost:4173/semiconductor-fab-challenge/ npm run e2e   # npm run preview
```
