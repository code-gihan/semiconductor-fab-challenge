//! The leaderboard: every author's best strategy on the ranked scenario,
//! best first. The site reads it as JSON from the `leaderboard` branch.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// The run every strategy is ranked on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    /// The name of the SMT2020 model.
    pub dataset: String,
    /// The length of the run, warm-up included.
    pub days: i64,
    pub warmup_days: i64,
    /// A strategy runs once with each seed; its score is the mean of the runs.
    pub seeds: Vec<u64>,
    /// The most lots a fab that keeps flowing holds on average over the
    /// scored weeks, finished or not. Lots are released at a fixed rate, so
    /// this mean is that rate times the mean time a lot stays in the fab
    /// (Little's law), lots that never finish included: over it, lots pile up.
    pub wip_limit_lots: u64,
}

impl Scenario {
    /// Dataset 1 (high volume, low mix) over the SMT2020 horizon in whole
    /// weeks: a year of warm-up, then three years measured, with seeds 1 to
    /// 5. The WIP limit is 1.2 times the 2,360.6 lots the SMT2020 rules hold
    /// on it on average.
    pub fn ranked() -> Scenario {
        Scenario {
            dataset: "HVLM_Model".to_owned(),
            days: 208 * 7,
            warmup_days: 52 * 7,
            seeds: (1..=5).collect(),
            wip_limit_lots: 2833,
        }
    }

    /// Whether the fab kept flowing under the scored strategy.
    pub fn flows(&self, score: &Score) -> bool {
        score.wip_mean_lots <= self.wip_limit_lots as f64
    }

    /// Strategies that keep the fab flowing first, by fewer queue time
    /// violations, then by fewer lots in the fab. The others follow by fewer
    /// lots in the fab, the nearest to flowing first, then by fewer
    /// violations. Ties go to the earlier submission.
    fn order(&self, a: &Entry, b: &Entry) -> Ordering {
        let (a_score, b_score) = (&a.score, &b.score);
        let violations = a_score.queue_time_violated_percent.total_cmp(&b_score.queue_time_violated_percent);
        let wip = a_score.wip_mean_lots.total_cmp(&b_score.wip_mean_lots);
        let score = match (self.flows(a_score), self.flows(b_score)) {
            (true, true) => violations.then(wip),
            (false, false) => wip.then(violations),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
        };
        score.then_with(|| a.submitted.cmp(&b.submitted))
    }
}

/// A strategy's run with one seed, counted since the warm-up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub seed: u64,
    /// Critical queue time segments violated, in percent.
    pub queue_time_violated_percent: f64,
    /// Critical queue time segments counted.
    pub queue_times: u64,
    /// Lots in the fab on average, finished or not: whether the fab flows.
    pub wip_mean_lots: f64,
    /// Of the lots that finished.
    pub cycle_time_days: f64,
    pub on_time_percent: f64,
}

/// A strategy's score: the means of its runs, one with each seed of the scenario.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Score {
    /// Critical queue time segments violated, in percent: what ranks.
    pub queue_time_violated_percent: f64,
    /// The sample standard deviation of the runs' violated percents.
    pub queue_time_violated_sd: f64,
    /// Critical queue time segments counted in all runs.
    pub queue_times: u64,
    pub wip_mean_lots: f64,
    pub cycle_time_days: f64,
    pub on_time_percent: f64,
    /// In the order of the scenario's seeds.
    pub runs: Vec<Run>,
}

impl Score {
    /// The score of two runs or more.
    pub fn of(runs: Vec<Run>) -> Score {
        let count = runs.len() as f64;
        let mean = |value: fn(&Run) -> f64| runs.iter().map(value).sum::<f64>() / count;
        let violated = mean(|run| run.queue_time_violated_percent);
        let squares: f64 = runs.iter().map(|run| (run.queue_time_violated_percent - violated).powi(2)).sum();
        Score {
            queue_time_violated_percent: violated,
            queue_time_violated_sd: (squares / (count - 1.0)).sqrt(),
            queue_times: runs.iter().map(|run| run.queue_times).sum(),
            wip_mean_lots: mean(|run| run.wip_mean_lots),
            cycle_time_days: mean(|run| run.cycle_time_days),
            on_time_percent: mean(|run| run.on_time_percent),
            runs,
        }
    }
}

/// One ranked strategy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    /// The GitHub login of the author.
    pub author: String,
    /// The issue the strategy was submitted in.
    pub issue: u64,
    /// When the issue was last edited, as GitHub gives it (ISO 8601, UTC).
    pub submitted: String,
    #[serde(flatten)]
    pub score: Score,
    /// The strategy as submitted, for anyone to open in the editor.
    pub strategy: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leaderboard {
    pub scenario: Scenario,
    /// Best first.
    pub entries: Vec<Entry>,
}

/// Where a submission ended up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// At this rank (from 1).
    Ranked(usize),
    /// Not entered: the author's entry at this rank is at least as good.
    Kept(usize),
}

impl Leaderboard {
    pub fn new(scenario: Scenario) -> Leaderboard {
        Leaderboard { scenario, entries: Vec::new() }
    }

    /// Enters `entry` in place of its author's entry, unless that one ranks
    /// at least as well.
    pub fn enter(&mut self, entry: Entry) -> Placement {
        if let Some(at) = self.entries.iter().position(|kept| kept.author == entry.author) {
            if self.scenario.order(&self.entries[at], &entry).is_le() {
                return Placement::Kept(at + 1);
            }
            self.entries.remove(at);
        }
        let at = self.entries.partition_point(|ranked| self.scenario.order(ranked, &entry).is_le());
        self.entries.insert(at, entry);
        Placement::Ranked(at + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(seed: u64, violated: f64, wip: f64) -> Run {
        Run {
            seed,
            queue_time_violated_percent: violated,
            queue_times: 100,
            wip_mean_lots: wip,
            cycle_time_days: 40.0,
            on_time_percent: 90.0,
        }
    }

    /// An entry whose two runs violate 1 point more and less than `violated`.
    fn entry(author: &str, violated: f64, wip: f64, submitted: &str) -> Entry {
        Entry {
            name: format!("{author}'s"),
            author: author.to_owned(),
            issue: 1,
            submitted: submitted.to_owned(),
            score: Score::of(vec![run(1, violated + 1.0, wip), run(2, violated - 1.0, wip)]),
            strategy: serde_json::json!({ "nodes": [], "keys": [] }),
        }
    }

    /// The WIP limit of the ranked scenario.
    fn limit() -> f64 {
        Scenario::ranked().wip_limit_lots as f64
    }

    #[test]
    fn scores_the_mean_of_the_runs() {
        let score = Score::of(vec![run(1, 4.0, 2000.0), run(2, 6.0, 2100.0), run(3, 8.0, 2200.0)]);
        assert_eq!(
            [score.queue_time_violated_percent, score.queue_time_violated_sd, score.wip_mean_lots],
            [6.0, 2.0, 2100.0]
        );
        assert_eq!(score.queue_times, 300);
        assert_eq!(score.runs.iter().map(|run| run.seed).collect::<Vec<_>>(), [1, 2, 3]);
    }

    fn authors(board: &Leaderboard) -> Vec<&str> {
        board.entries.iter().map(|entry| entry.author.as_str()).collect()
    }

    #[test]
    fn ranks_by_violations_then_wip_then_submission() {
        let mut board = Leaderboard::new(Scenario::ranked());
        assert_eq!(board.enter(entry("a", 12.0, 2400.0, "2026-12-18T10:00:00Z")), Placement::Ranked(1));
        assert_eq!(board.enter(entry("b", 10.0, 2700.0, "2026-12-18T11:00:00Z")), Placement::Ranked(1));
        assert_eq!(board.enter(entry("c", 12.0, 2300.0, "2026-12-18T12:00:00Z")), Placement::Ranked(2));
        assert_eq!(board.enter(entry("d", 12.0, 2300.0, "2026-12-18T13:00:00Z")), Placement::Ranked(3));
        assert_eq!(authors(&board), ["b", "c", "d", "a"]);
    }

    #[test]
    fn ranks_a_fab_that_clogs_after_every_one_that_flows() {
        let mut board = Leaderboard::new(Scenario::ranked());
        board.enter(entry("a", 12.0, limit(), "2026-12-18T10:00:00Z"));
        board.enter(entry("b", 3.0, 4.0 * limit(), "2026-12-18T10:00:00Z"));
        board.enter(entry("c", 9.0, 1.5 * limit(), "2026-12-18T10:00:00Z"));
        assert_eq!(board.enter(entry("d", 1.0, limit() + 0.01, "2026-12-18T10:00:00Z")), Placement::Ranked(2));
        assert_eq!(board.enter(entry("e", 16.0, 0.85 * limit(), "2026-12-18T10:00:00Z")), Placement::Ranked(2));
        assert_eq!(authors(&board), ["a", "e", "d", "c", "b"]);
    }

    #[test]
    fn a_fab_that_holds_too_many_lots_clogs_however_short_the_cycle_times_of_the_lots_that_finish() {
        // Lots that stop for good leave the cycle time to the few that finish.
        let stopped = Run { cycle_time_days: 21.4, ..run(1, 0.5, 11.0 * limit()) };
        let score = Score::of(vec![stopped.clone(), Run { seed: 2, ..stopped }]);
        assert!(!Scenario::ranked().flows(&score));
        let mut board = Leaderboard::new(Scenario::ranked());
        board.enter(entry("a", 16.0, 0.85 * limit(), "2026-12-18T10:00:00Z"));
        let clogged = Entry { score, ..entry("b", 0.0, 0.0, "2026-12-18T10:00:00Z") };
        assert_eq!(board.enter(clogged), Placement::Ranked(2));
    }

    #[test]
    fn keeps_each_authors_best() {
        let mut board = Leaderboard::new(Scenario::ranked());
        board.enter(entry("a", 12.0, 2400.0, "2026-12-18T10:00:00Z"));
        board.enter(entry("b", 11.0, 2400.0, "2026-12-18T10:00:00Z"));
        assert_eq!(board.enter(entry("a", 12.0, 2400.0, "2026-12-18T11:00:00Z")), Placement::Kept(2));
        assert_eq!(board.enter(entry("a", 10.0, 2400.0, "2026-12-18T12:00:00Z")), Placement::Ranked(1));
        assert_eq!(authors(&board), ["a", "b"]);
        assert_eq!(board.entries[0].score.queue_time_violated_percent, 10.0);
        // Fewer violations do not make up for a fab that clogs.
        assert_eq!(board.enter(entry("a", 1.0, 1.5 * limit(), "2026-12-18T13:00:00Z")), Placement::Kept(1));
    }

    #[test]
    fn reads_what_it_writes() {
        let mut board = Leaderboard::new(Scenario::ranked());
        board.enter(entry("a", 12.5, 2400.25, "2026-12-18T10:00:00Z"));
        let json = serde_json::to_string(&board).unwrap();
        assert!(json.starts_with(
            r#"{"scenario":{"dataset":"HVLM_Model","days":1456,"warmupDays":364,"seeds":[1,2,3,4,5],"wipLimitLots":2833}"#
        ));
        assert!(json.contains(r#""queueTimeViolatedPercent":12.5,"queueTimeViolatedSd":1.4142135623730951"#));
        assert!(json.contains(r#""wipMeanLots":2400.25,"#));
        assert!(json.contains(r#""runs":[{"seed":1,"queueTimeViolatedPercent":13.5,"#));
        assert_eq!(serde_json::from_str::<Leaderboard>(&json).unwrap(), board);
    }
}
