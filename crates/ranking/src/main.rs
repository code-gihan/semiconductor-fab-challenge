//! Ranks a strategy submitted through the repository's "Strategy" issue form,
//! in two steps so that runs of several submissions can overlap, and scores a
//! strategy file the same way for anyone:
//!
//! ```text
//! ranking score <issue.json> <entry.json>
//! ranking enter <entry.json> <leaderboard.json>
//! ranking evaluate <strategy.json>
//! ```
//!
//! `score` runs the issue's strategy on the ranked scenario, once with each
//! seed and all at once, and writes its leaderboard entry; a strategy that
//! cannot be ranked writes no entry, and the comment that answers the issue is
//! printed instead. `issue.json` is what
//! `gh issue view <number> --json number,author,body,updatedAt` prints.
//!
//! `enter` enters the entry in the leaderboard (a missing one starts empty),
//! which it rewrites, and prints the comment that answers the issue. It is
//! quick, so the leaderboard can be read, entered and published again when
//! another run published first.
//!
//! `evaluate` scores a strategy file as `score` does and prints the scenario,
//! whether the fab keeps flowing and the score, every run included, as JSON.
//! Strategies written by programs can so be scored exactly as ranked.
//!
//! The exit status is non-zero only when a step cannot be made at all, and
//! when `evaluate` is given a strategy that cannot be ranked.

mod leaderboard;
mod submission;

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

use serde::Serialize;
use smt2020::{Column, Config, Dataset, Report, SimTime, Simulation, Strategy};

use leaderboard::{Entry, Leaderboard, Placement, Run, Scenario, Score};
use submission::{Issue, Submission};

const USAGE: &str = "usage: ranking score <issue.json> <entry.json>\n       \
                     ranking enter <entry.json> <leaderboard.json>\n       \
                     ranking evaluate <strategy.json>";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match arguments.as_slice() {
        ["score", issue, entry] => score(Path::new(issue), Path::new(entry)),
        ["enter", entry, leaderboard] => enter(Path::new(entry), Path::new(leaderboard)),
        ["evaluate", strategy] => evaluate(Path::new(strategy)),
        _ => Err(USAGE.into()),
    };
    match done {
        Ok(comment) => {
            print!("{comment}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the issue's strategy and writes its entry; returns the comment for a
/// strategy that cannot be ranked, or nothing.
fn score(issue: &Path, entry: &Path) -> Result<String, Box<dyn Error>> {
    let issue: Issue = serde_json::from_str(&std::fs::read_to_string(issue)?)?;
    let submission = match Submission::from_issue(&issue) {
        Ok(submission) => submission,
        Err(problem) => return Ok(refusal(&problem)),
    };
    let score = match score_on(&Scenario::ranked(), &submission.strategy)? {
        Ok(score) => score,
        Err(problem) => return Ok(refusal(&problem)),
    };
    let scored = Entry {
        name: submission.name,
        author: issue.author.login,
        issue: issue.number,
        submitted: issue.updated_at,
        score,
        strategy: submission.json,
    };
    std::fs::write(entry, serde_json::to_string(&scored)?)?;
    Ok(String::new())
}

/// What `evaluate` prints.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Evaluation {
    scenario: Scenario,
    flows: bool,
    #[serde(flatten)]
    score: Score,
}

/// Scores a strategy file on the ranked scenario and returns the evaluation as JSON.
fn evaluate(strategy: &Path) -> Result<String, Box<dyn Error>> {
    let strategy = Strategy::from_json(&std::fs::read_to_string(strategy)?)?;
    let scenario = Scenario::ranked();
    let score = score_on(&scenario, &strategy)??;
    let flows = scenario.flows(&score);
    Ok(serde_json::to_string_pretty(&Evaluation { scenario, flows, score })? + "\n")
}

/// Enters the entry in the leaderboard and returns the comment that answers its issue.
fn enter(entry: &Path, leaderboard: &Path) -> Result<String, Box<dyn Error>> {
    let entry: Entry = serde_json::from_str(&std::fs::read_to_string(entry)?)?;
    let mut board = match std::fs::read_to_string(leaderboard) {
        Ok(json) => serde_json::from_str::<Leaderboard>(&json)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Leaderboard::new(Scenario::ranked()),
        Err(error) => return Err(error.into()),
    };
    if board.scenario != Scenario::ranked() {
        return Err("the leaderboard was ranked on another scenario".into());
    }
    let result = result_in_words(&entry.score, board.scenario.seeds.len());
    let clogs = if board.scenario.flows(&entry.score) {
        String::new()
    } else {
        format!(
            "\n\nThe fab held {:.0} lots on average, finished or not, over the limit of {}, 1.2 times what \
             the SMT2020 rules hold: the fab clogs. It ranks after every strategy that keeps the fab flowing.",
            entry.score.wip_mean_lots, board.scenario.wip_limit_lots
        )
    };
    let placement = board.enter(entry);
    std::fs::write(leaderboard, serde_json::to_string_pretty(&board)? + "\n")?;
    Ok(match placement {
        Placement::Ranked(rank) => format!(
            "Ranked **#{rank}** of {}: {result}.{clogs}\n\nThe ranking on the site shows it within a few minutes.\n",
            board.entries.len()
        ),
        Placement::Kept(rank) => format!(
            "This strategy scored {result}.{clogs}\n\nYour strategy at **#{rank}** ranks at least as well, so it stays.\n"
        ),
    })
}

/// Runs `strategy` on the scenario with each of its seeds, all at once, and
/// scores it; the problem if no lot finished in a run, which then has no
/// mean cycle time.
fn score_on(scenario: &Scenario, strategy: &Strategy) -> smt2020::Result<Result<Score, String>> {
    let dataset = Dataset::hvlm()?;
    let dataset = &dataset;
    let runs: Vec<Run> = std::thread::scope(|scope| {
        let runs: Vec<_> =
            scenario.seeds.iter().map(|&seed| scope.spawn(move || run(dataset, strategy, scenario, seed))).collect();
        runs.into_iter()
            .map(|run| run.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect::<smt2020::Result<_>>()
    })?;
    if let Some(stopped) = runs.iter().find(|run| run.cycle_time_days.is_nan()) {
        return Ok(Err(format!(
            "No lot finished in the scored weeks of the run with seed {}: the fab stopped under this strategy.",
            stopped.seed
        )));
    }
    Ok(Ok(Score::of(runs)))
}

/// Runs `strategy` on the scenario with `seed`. The run counts the queue
/// times since the warm-up up to the last week, which ends it.
fn run(dataset: &Dataset, strategy: &Strategy, scenario: &Scenario, seed: u64) -> smt2020::Result<Run> {
    let config = Config {
        seed,
        warmup: SimTime::from_days(scenario.warmup_days),
        strategy: Some(strategy.clone()),
        ..Config::default()
    };
    let run = Simulation::new(dataset, &config, |_| {})?.run(SimTime::from_days(scenario.days))?;
    let week = run.weeks().last().ok_or_else(|| smt2020::Error::new("the scenario ends before its first week"))?;
    let fab = run.report(Report::Fab);
    let first = |column: &str| match fab.column(column) {
        Some(Column::Float(values)) => values[0],
        _ => unreachable!("the fab report has the column {column} of numbers"),
    };
    let queue_time_violated_percent = match week.queue_times {
        0 => 0.0,
        all => 100.0 * week.queue_time_violations as f64 / all as f64,
    };
    Ok(Run {
        seed,
        queue_time_violated_percent,
        queue_times: week.queue_times,
        wip_mean_lots: first("wip_mean_lots"),
        cycle_time_days: first("cycle_time_mean_days"),
        on_time_percent: first("on_time_percent"),
    })
}

fn result_in_words(score: &Score, runs: usize) -> String {
    format!(
        "{:.2} % (standard deviation {:.2}) of the critical queue times violated over {runs} runs of {} in all, \
         a mean cycle time of {:.2} days and {:.1} % of lots on time",
        score.queue_time_violated_percent,
        score.queue_time_violated_sd,
        score.queue_times,
        score.cycle_time_days,
        score.on_time_percent
    )
}

/// The comment for a strategy that cannot be ranked, quoting the problem in
/// a code block so that nothing in it is read as Markdown.
fn refusal(problem: &str) -> String {
    let longest_run = problem.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest_run.max(2) + 1);
    format!(
        "This strategy could not be ranked:\n\n{fence}text\n{problem}\n{fence}\n\n\
         Fix it in the editor on the site and submit it again, or edit this issue.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_quote_the_problem_in_a_longer_fence() {
        assert_eq!(
            refusal("unknown variant `x`"),
            "This strategy could not be ranked:\n\n```text\nunknown variant `x`\n```\n\n\
             Fix it in the editor on the site and submit it again, or edit this issue.\n"
        );
        assert!(refusal("a ```` b").contains("`````text\na ```` b\n`````"));
    }

    /// Runs the SMT2020 rules on the ranked scenario.
    #[test]
    #[ignore = "takes a few minutes"]
    fn the_wip_limit_is_a_fifth_over_the_rules() {
        let scenario = Scenario::ranked();
        let no_keys = Strategy::from_json(r#"{ "nodes": [], "keys": [] }"#).unwrap();
        let rules = score_on(&scenario, &no_keys).unwrap().unwrap();
        println!("{}", serde_json::to_string_pretty(&rules).unwrap());
        assert_eq!((1.2 * rules.wip_mean_lots).round() as u64, scenario.wip_limit_lots);
    }
}
