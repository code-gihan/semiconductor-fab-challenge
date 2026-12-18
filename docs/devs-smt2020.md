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

The SMT2020 data is not in this repository. A dataset is read from an AutoSched model folder
(`options.def` and the files it lists):

```rust
let dataset = Dataset::load("data/SMT2020/AutoSched/dataset 1")?;
```

Hosts without a file system pass a reader instead: `Dataset::from_reader(name, |file| …)` is asked
for each file the model uses, and only those are read.

### Running

```sh
cargo run --release -p smt2020 --example run -- "<AutoSched model folder>" <days> [<warm-up days> [<seed>]]
```

`Simulation::new(&dataset, &config, on_week)` builds the fab; `run(end)` returns a `Run` whose
`report(Report::…)` gives the fab, product, priority, tool group, area, tool, queue-time and
step flow-factor reports as tables. `Config::ranks` replaces every tool group's lot ranking with
one list of criteria (`priority`, `least_setup`, `fifo`, `critical_ratio`,
`queue_time_critical_ratio`, `queue_time_slack`), applied in order.

### Tests

`cargo test -p smt2020` runs the mechanism tests on small hand-computable fabs. The tests that
load the published datasets are ignored by default; they read the data from the folder
`SMT2020_DATA` names (by default `data/SMT2020`, which git ignores):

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

## In the browser

`sim-wasm` exports `FabDataset.load(name, read)` and `runFab(dataset, days, warmupDays, seed,
ranks, onWeek)`. The worker ([`web/src/engine/fab.worker.ts`](../web/src/engine/fab.worker.ts)):

- reads the files of the model folder the visitor chooses with `FileReaderSync`, file by file as
  the parser asks for them; nothing is uploaded;
- keeps one dataset in WebAssembly memory and frees it when another replaces it, keeping it if the
  new one fails to load;
- posts each simulated week as it passes (`onWeek`), then the reports as plain objects of typed
  arrays, which need no freeing.

Everything is driven by events: worker messages, input events, and a `ResizeObserver` for the
chart's width. There is no polling and no timer.

Measured on dataset 1, 13 weeks (27.1 million transitions): about 8.7 s, and 8 MB of WebAssembly
memory that stayed the same over repeated runs and dataset reloads.
