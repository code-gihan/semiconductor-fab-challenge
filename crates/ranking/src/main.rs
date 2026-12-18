//! Ranks a strategy submitted through the repository's "Strategy" issue form,
//! in two steps so that runs of several submissions can overlap:
//!
//! ```text
//! ranking score <SMT2020 dataset folder> <issue.json> <entry.json>
//! ranking enter <entry.json> <leaderboard.json>
//! ```
//!
//! `score` runs the issue's strategy on the ranked scenario and writes its
//! leaderboard entry; a strategy that cannot be ranked writes no entry, and
//! the comment that answers the issue is printed instead. `issue.json` is what
//! `gh issue view <number> --json number,author,body,updatedAt` prints.
//!
//! `enter` enters the entry in the leaderboard (a missing one starts empty),
//! which it rewrites, and prints the comment that answers the issue. It is
//! quick, so the leaderboard can be read, entered and published again when
//! another run published first.
//!
//! The exit status is non-zero only when a step cannot be made at all.

mod leaderboard;
mod submission;

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

use smt2020::{Column, Config, Dataset, Report, SimTime, Simulation, Strategy};

use leaderboard::{Entry, Leaderboard, Placement, Scenario};
use submission::{Issue, Submission};

const USAGE: &str = "usage: ranking score <SMT2020 dataset folder> <issue.json> <entry.json>\n       \
                     ranking enter <entry.json> <leaderboard.json>";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match arguments.as_slice() {
        ["score", dataset, issue, entry] => score(Path::new(dataset), Path::new(issue), Path::new(entry)),
        ["enter", entry, leaderboard] => enter(Path::new(entry), Path::new(leaderboard)),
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
fn score(dataset: &Path, issue: &Path, entry: &Path) -> Result<String, Box<dyn Error>> {
    let issue: Issue = serde_json::from_str(&std::fs::read_to_string(issue)?)?;
    let submission = match Submission::from_issue(&issue) {
        Ok(submission) => submission,
        Err(problem) => return Ok(refusal(&problem)),
    };
    let scenario = Scenario::ranked();
    let dataset = Dataset::load(dataset)?;
    if dataset.name() != scenario.dataset {
        return Err(format!("the ranked scenario runs {}, not {}", scenario.dataset, dataset.name()).into());
    }
    let score = run(&dataset, submission.strategy, &scenario)?;
    // With no lot finished, the means are not numbers, which an entry cannot hold.
    if score.cycle_time_days.is_nan() {
        return Ok(refusal("No lot finished in the scored weeks: the fab stopped under this strategy."));
    }
    let scored = Entry {
        name: submission.name,
        author: issue.author.login,
        issue: issue.number,
        submitted: issue.updated_at,
        queue_time_violated_percent: score.violated_percent,
        queue_times: score.queue_times,
        cycle_time_days: score.cycle_time_days,
        on_time_percent: score.on_time_percent,
        strategy: submission.json,
    };
    std::fs::write(entry, serde_json::to_string(&scored)?)?;
    Ok(String::new())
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
    let result = result_in_words(&entry);
    let clogs = if board.scenario.flows(&entry) {
        String::new()
    } else {
        format!(
            "\n\nThe mean cycle time is over the limit of {:.2} days, 1.2 times that of the SMT2020 rules: \
             the fab clogs. It ranks after every strategy that keeps the fab flowing.",
            board.scenario.cycle_time_limit_days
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

struct Score {
    violated_percent: f64,
    queue_times: u64,
    cycle_time_days: f64,
    on_time_percent: f64,
}

/// Runs `strategy` on the scenario. Its score counts the queue times since
/// the warm-up up to the last week, which ends the run.
fn run(dataset: &Dataset, strategy: Strategy, scenario: &Scenario) -> smt2020::Result<Score> {
    let config = Config {
        seed: scenario.seed,
        warmup: SimTime::from_days(scenario.warmup_days),
        strategy: Some(strategy),
        ..Config::default()
    };
    let run = Simulation::new(dataset, &config, |_| {})?.run(SimTime::from_days(scenario.days))?;
    let week = run.weeks().last().ok_or_else(|| smt2020::Error::new("the scenario ends before its first week"))?;
    let fab = run.report(Report::Fab);
    let first = |column: &str| match fab.column(column) {
        Some(Column::Float(values)) => values[0],
        _ => unreachable!("the fab report has the column {column} of numbers"),
    };
    let violated_percent = match week.queue_times {
        0 => 0.0,
        all => 100.0 * week.queue_time_violations as f64 / all as f64,
    };
    Ok(Score {
        violated_percent,
        queue_times: week.queue_times,
        cycle_time_days: first("cycle_time_mean_days"),
        on_time_percent: first("on_time_percent"),
    })
}

fn result_in_words(entry: &Entry) -> String {
    format!(
        "{:.2} % of {} critical queue times violated, a mean cycle time of {:.2} days and {:.1} % of lots on time",
        entry.queue_time_violated_percent, entry.queue_times, entry.cycle_time_days, entry.on_time_percent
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

    /// Runs the SMT2020 rules on the ranked scenario, from the folder
    /// `SMT2020_DATA` names (by default `data/SMT2020`), as the data tests of
    /// smt2020 do.
    #[test]
    #[ignore = "needs the SMT2020 data and about two minutes"]
    fn the_cycle_time_limit_is_a_fifth_over_the_rules() {
        let root = std::env::var_os("SMT2020_DATA").map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/SMT2020"),
            std::path::PathBuf::from,
        );
        let dataset = Dataset::load(root.join("AutoSched/dataset 1")).unwrap();
        let scenario = Scenario::ranked();
        let no_keys = Strategy::from_json(r#"{ "nodes": [], "keys": [] }"#).unwrap();
        let rules = run(&dataset, no_keys, &scenario).unwrap();
        assert_eq!((1.2 * rules.cycle_time_days * 100.0).round() / 100.0, scenario.cycle_time_limit_days);
    }
}
