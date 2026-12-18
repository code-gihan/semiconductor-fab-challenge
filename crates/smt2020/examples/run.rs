//! Runs an SMT2020 dataset and prints the fab, product, area and queue time
//! reports as CSV. With a strategy file (`docs/strategy.md`), every tool group
//! ranks its lots by it.
//!
//! ```text
//! cargo run --release -p smt2020 --example run -- "<AutoSched model folder>" <days> [<warm-up days> [<seed> [<strategy file>]]]
//! ```

use smt2020::{Config, Dataset, Report, SimTime, Simulation, Strategy};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [path, days, rest @ ..] = arguments.as_slice() else {
        return Err("usage: run <AutoSched model folder> <days> [<warm-up days> [<seed> [<strategy file>]]]".into());
    };
    let days: i64 = days.parse()?;
    let warmup: i64 = rest.first().map_or(Ok(0), |days| days.parse())?;
    let seed: u64 = rest.get(1).map_or(Ok(1), |seed| seed.parse())?;
    let strategy = match rest.get(2) {
        Some(file) => Some(Strategy::from_json(&std::fs::read_to_string(file)?)?),
        None => None,
    };

    let dataset = Dataset::load(path)?;
    let config = Config { seed, warmup: SimTime::from_days(warmup), strategy, ..Config::default() };
    let simulation = Simulation::new(&dataset, &config, |week| {
        eprintln!("day {:>4}: {} lots in the fab", week.time.to_day(), week.wip);
    })?;
    let run = simulation.run(SimTime::from_days(days))?;

    let seconds = run.elapsed().as_secs_f64();
    println!(
        "{}: {days} days in {seconds:.2} s, {} transitions ({:.1} million per second)",
        dataset.name(),
        run.transitions(),
        run.transitions() as f64 / seconds / 1e6
    );
    for report in [Report::Fab, Report::Products, Report::Areas, Report::QueueTimes] {
        print!("{}", run.report(report));
    }
    Ok(())
}
