//! Runs an SMT2020 dataset and prints the fab and queue time reports.
//!
//! ```text
//! cargo run --release -p smt2020 --example run -- "<AutoSched model folder>" <days> [<warm-up days> [<seed>]]
//! ```

use smt2020::{Config, Dataset, Report, SimTime, Simulation};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [path, days, rest @ ..] = arguments.as_slice() else {
        return Err("usage: run <AutoSched model folder> <days> [<warm-up days> [<seed>]]".into());
    };
    let days: i64 = days.parse()?;
    let warmup: i64 = rest.first().map_or(Ok(0), |days| days.parse())?;
    let seed: u64 = rest.get(1).map_or(Ok(1), |seed| seed.parse())?;

    let dataset = Dataset::load(path)?;
    let config = Config { seed, warmup: SimTime::from_days(warmup), ..Config::default() };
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
    print!("{}", run.report(Report::Fab));
    print!("{}", run.report(Report::QueueTimes));
    Ok(())
}
