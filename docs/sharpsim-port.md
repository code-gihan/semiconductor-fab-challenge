# des-engine: the SharpSim port

[`crates/des-engine`](../crates/des-engine) is a discrete-event simulation engine for Rust and
WebAssembly, ported from [SharpSim](https://github.com/kwoo-lee/SharpSim) (C#, MIT). It keeps
SharpSim's structure and public API: events, a pending event set with three interchangeable
implementations, a simulation clock, nodes, distributions. Names follow Rust conventions
(`RetrieveNext` → `retrieve_next`).

```rust
use des_engine::{EventList, History, SimTime, Simulation};

struct NoHistory;

impl History for NoHistory {
    fn initialize_report(&mut self, _now: SimTime) {}
    fn report_weekly(&mut self, _now: SimTime) {}
}

let mut sim = Simulation::new(EventList::new(), NoHistory);
sim.delay(5, vec![Box::new(|sim| println!("[t={}] hello", sim.now()))]);
sim.delay(10, vec![Box::new(|sim| println!("[t={}] world!", sim.now()))]);
sim.run(100);
```

- [`examples/demo.rs`](../crates/des-engine/examples/demo.rs): a source and a machine built from
  nodes and events (`cargo run -p des-engine --example demo`).
- [`examples/event_list_bench.rs`](../crates/des-engine/examples/event_list_bench.rs): SharpSim's
  event list benchmark (`cargo run -p des-engine --release --example event_list_bench`).

## SharpSim to des-engine

| SharpSim (C#) | des-engine (Rust) |
| --- | --- |
| `Simulation<THistory>`, `ISimulation` | `Simulation<H>` |
| `IHistory` | `History` |
| `IEvent`, `Event<TNode>` | `Event<H>` |
| `TimeDelayEvent`, `Action` | `TimeDelayEvent<H>`, `Action<H>` |
| `IEventList` | `PendingEventSet<T>` |
| `EventList`, `MListEventList`, `MultiTierMListEventList` | same names |
| `SimTime` | `SimTime` |
| `SimObject` | `SimObject` |
| `ISimNode`, `SimNode<TSim, THistory>` | `SimNode<H>`, `SimNodeBase<S, E>` |
| `Distribution` and subclasses, `DistributionType` | `Distribution`, `DistributionType` |
| `Statistics` | `statistics` |
| `System.Random` shared by all distributions | `Random`, passed to each draw |
| `LogHandler` | the [`log`](https://docs.rs/log) facade |
| `SharpSim.Test`, `EventListBenchmark`, `Demo` | `tests/`, `examples/` |

## Where it differs, and why

**Ownership.** C# events hold node references and reach the simulation through `Node.Sim`. In Rust
the simulation is passed in: `Event::execute(self: Box<Self>, sim: &mut Simulation<H>)`. Nodes are
shared as `NodeRef<N>` (`Rc<RefCell<N>>`), and `SimNode::initialize(this, sim)` receives the node's
own handle so it can schedule events that point back at it (C# passes `this`). Callbacks are
`FnOnce(&mut Simulation<H>)`. `SimNodeBase` holds what the C# base class did (entities, state, time
of the last state change).

**Event order.** Every entry carries an `EventId`, its time plus an insertion number. Events due at
the same time come back first-in, first-out, and all three pending event sets hand back exactly the
same sequence; in C# the order of simultaneous events was unspecified. `schedule` and `delay` return
the id, and `Simulation::cancel(id)` takes an event back (C# called `Remove` on the list directly).

**API shape.** `Run(end, warmUp = default)` becomes `run(end)` and `run_with_warm_up(end, warm_up)`.
The warm-up and weekly reports are customized through `History` rather than by overriding
`OnWarmUpEnd` and `WeeklyReport`. `ISimulation` is not ported: there is one simulation type.

**SimTime.** Still whole milliseconds, and plain numbers still mean seconds. Fractional seconds are
rounded to the nearest millisecond instead of truncated (C# turned 1.005 s into 1.004 s, and the
`float` constructor dropped fractions entirely). Multiplying and dividing scale a span by a number,
and dividing two spans gives their ratio; in C# these operators mixed milliseconds and seconds.
Operators without a meaning for times (time × time) and the `DateTime` conversion are left out.
`total_*` return fractional values, as `TimeSpan` does; `to_day`, `to_hours`, `to_minutes` truncate.

**Distributions.** One `Distribution` type with its parameters checked when it is built; invalid
parameters give an error instead of an exception at draw time, a log line, or a silent constant.
Fixed along the way:
- Triangle: the lower branch used `min + sqrt(s·u)`; it is now `min + sqrt(u·(max − min)·(mode − min))`.
  Equal `min` and `max`, and a draw of exactly 0, no longer throw.
- Gamma: the scale `beta` was never set, so every draw was 0. It now has shape and scale
  (`Statistics` keeps shape = mean, scale 1).
- Normal: `GetDistribution` threw `NotImplementedException`; it now builds `Normal(mean, offset)`.
- Draws come from a `Random` the caller passes in (SplitMix64, open interval (0, 1)), so each run is
  reproducible from its seed; C# shared one static `Random(0)` across the process.

**Pending event sets.** The algorithms are unchanged. `MultiTierMListEventList` also stores where
each tier ends, so a finer tier ends exactly where its coarser tier resumes; in C#, floating-point
rounding at that boundary could send an event to the overflow ahead of earlier ones, or into a
bucket already drained. Rebuilding from the overflow scans for the time range instead of sorting it
(the buckets are sorted when drained anyway).

**Demo.** A machine was reserved only when its start event ran, so two jobs could be handed to the
same idle machine at the same instant. The port reserves it when the job is assigned.

## License

The port is derived from SharpSim; its MIT license notice is in
[`crates/des-engine/LICENSE-SharpSim`](../crates/des-engine/LICENSE-SharpSim).
