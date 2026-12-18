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
    pub seed: u64,
    /// The longest mean cycle time of a fab that keeps flowing. Over it, lots
    /// pile up faster than the fab finishes them.
    pub cycle_time_limit_days: f64,
}

impl Scenario {
    /// Dataset 1 (high volume, low mix) over the SMT2020 horizon in whole
    /// weeks: a year of warm-up, then three years measured. The cycle time
    /// limit is 1.2 times the 41.935 days of the SMT2020 rules on it.
    pub fn ranked() -> Scenario {
        Scenario {
            dataset: "HVLM_Model".to_owned(),
            days: 208 * 7,
            warmup_days: 52 * 7,
            seed: 1,
            cycle_time_limit_days: 50.32,
        }
    }

    /// Whether the fab kept flowing under the entry's strategy.
    pub fn flows(&self, entry: &Entry) -> bool {
        entry.cycle_time_days <= self.cycle_time_limit_days
    }

    /// Strategies that keep the fab flowing first, by fewer queue time
    /// violations, then by the shorter mean cycle time. The others follow by
    /// the shorter mean cycle time, the nearest to flowing first, then by fewer
    /// violations. Ties go to the earlier submission.
    fn order(&self, a: &Entry, b: &Entry) -> Ordering {
        let violations = a.queue_time_violated_percent.total_cmp(&b.queue_time_violated_percent);
        let cycle_time = a.cycle_time_days.total_cmp(&b.cycle_time_days);
        let score = match (self.flows(a), self.flows(b)) {
            (true, true) => violations.then(cycle_time),
            (false, false) => cycle_time.then(violations),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
        };
        score.then_with(|| a.submitted.cmp(&b.submitted))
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
    /// The score: critical queue time segments violated, in percent.
    pub queue_time_violated_percent: f64,
    /// Critical queue time segments completed.
    pub queue_times: u64,
    pub cycle_time_days: f64,
    pub on_time_percent: f64,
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

    fn entry(author: &str, violated: f64, cycle_time: f64, submitted: &str) -> Entry {
        Entry {
            name: format!("{author}'s"),
            author: author.to_owned(),
            issue: 1,
            submitted: submitted.to_owned(),
            queue_time_violated_percent: violated,
            queue_times: 100,
            cycle_time_days: cycle_time,
            on_time_percent: 90.0,
            strategy: serde_json::json!({ "nodes": [], "keys": [] }),
        }
    }

    fn authors(board: &Leaderboard) -> Vec<&str> {
        board.entries.iter().map(|entry| entry.author.as_str()).collect()
    }

    #[test]
    fn ranks_by_violations_then_cycle_time_then_submission() {
        let mut board = Leaderboard::new(Scenario::ranked());
        assert_eq!(board.enter(entry("a", 12.0, 40.0, "2026-12-18T10:00:00Z")), Placement::Ranked(1));
        assert_eq!(board.enter(entry("b", 10.0, 45.0, "2026-12-18T11:00:00Z")), Placement::Ranked(1));
        assert_eq!(board.enter(entry("c", 12.0, 39.0, "2026-12-18T12:00:00Z")), Placement::Ranked(2));
        assert_eq!(board.enter(entry("d", 12.0, 39.0, "2026-12-18T13:00:00Z")), Placement::Ranked(3));
        assert_eq!(authors(&board), ["b", "c", "d", "a"]);
    }

    #[test]
    fn ranks_a_fab_that_clogs_after_every_one_that_flows() {
        let mut board = Leaderboard::new(Scenario::ranked());
        board.enter(entry("a", 12.0, 50.32, "2026-12-18T10:00:00Z"));
        board.enter(entry("b", 3.0, 196.0, "2026-12-18T10:00:00Z"));
        board.enter(entry("c", 9.0, 76.0, "2026-12-18T10:00:00Z"));
        assert_eq!(board.enter(entry("d", 1.0, 50.33, "2026-12-18T10:00:00Z")), Placement::Ranked(2));
        assert_eq!(board.enter(entry("e", 16.0, 41.9, "2026-12-18T10:00:00Z")), Placement::Ranked(2));
        assert_eq!(authors(&board), ["a", "e", "d", "c", "b"]);
    }

    #[test]
    fn keeps_each_authors_best() {
        let mut board = Leaderboard::new(Scenario::ranked());
        board.enter(entry("a", 12.0, 40.0, "2026-12-18T10:00:00Z"));
        board.enter(entry("b", 11.0, 40.0, "2026-12-18T10:00:00Z"));
        assert_eq!(board.enter(entry("a", 12.0, 40.0, "2026-12-18T11:00:00Z")), Placement::Kept(2));
        assert_eq!(board.enter(entry("a", 10.0, 40.0, "2026-12-18T12:00:00Z")), Placement::Ranked(1));
        assert_eq!(authors(&board), ["a", "b"]);
        assert_eq!(board.entries[0].queue_time_violated_percent, 10.0);
        // Fewer violations do not make up for a fab that clogs.
        assert_eq!(board.enter(entry("a", 1.0, 60.0, "2026-12-18T13:00:00Z")), Placement::Kept(1));
    }

    #[test]
    fn reads_what_it_writes() {
        let mut board = Leaderboard::new(Scenario::ranked());
        board.enter(entry("a", 12.5, 40.25, "2026-12-18T10:00:00Z"));
        let json = serde_json::to_string(&board).unwrap();
        assert!(json.starts_with(
            r#"{"scenario":{"dataset":"HVLM_Model","days":1456,"warmupDays":364,"seed":1,"cycleTimeLimitDays":50.32}"#
        ));
        assert!(json.contains(r#""queueTimeViolatedPercent":12.5"#));
        assert_eq!(serde_json::from_str::<Leaderboard>(&json).unwrap(), board);
    }
}
