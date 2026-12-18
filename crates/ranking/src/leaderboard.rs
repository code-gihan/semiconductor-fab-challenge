//! The leaderboard: every author's best strategy on the ranked scenario,
//! best first. The site reads it as JSON from the `leaderboard` branch.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// The run every strategy is ranked on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    /// The name of the SMT2020 model.
    pub dataset: String,
    /// The length of the run, warm-up included.
    pub days: i64,
    pub warmup_days: i64,
    pub seed: u64,
}

impl Scenario {
    /// Dataset 1 (high volume, low mix) over the SMT2020 horizon in whole
    /// weeks: a year of warm-up, then three years measured.
    pub fn ranked() -> Scenario {
        Scenario { dataset: "HVLM_Model".to_owned(), days: 208 * 7, warmup_days: 52 * 7, seed: 1 }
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

impl Entry {
    /// Fewer queue time violations first, then the shorter mean cycle time,
    /// then the earlier submission.
    fn order(&self, other: &Entry) -> Ordering {
        self.queue_time_violated_percent
            .total_cmp(&other.queue_time_violated_percent)
            .then(self.cycle_time_days.total_cmp(&other.cycle_time_days))
            .then_with(|| self.submitted.cmp(&other.submitted))
    }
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
            if self.entries[at].order(&entry).is_le() {
                return Placement::Kept(at + 1);
            }
            self.entries.remove(at);
        }
        let at = self.entries.partition_point(|ranked| ranked.order(&entry).is_le());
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
    fn keeps_each_authors_best() {
        let mut board = Leaderboard::new(Scenario::ranked());
        board.enter(entry("a", 12.0, 40.0, "2026-12-18T10:00:00Z"));
        board.enter(entry("b", 11.0, 40.0, "2026-12-18T10:00:00Z"));
        assert_eq!(board.enter(entry("a", 12.0, 40.0, "2026-12-18T11:00:00Z")), Placement::Kept(2));
        assert_eq!(board.enter(entry("a", 10.0, 40.0, "2026-12-18T12:00:00Z")), Placement::Ranked(1));
        assert_eq!(authors(&board), ["a", "b"]);
        assert_eq!(board.entries[0].queue_time_violated_percent, 10.0);
    }

    #[test]
    fn reads_what_it_writes() {
        let mut board = Leaderboard::new(Scenario::ranked());
        board.enter(entry("a", 12.5, 40.25, "2026-12-18T10:00:00Z"));
        let json = serde_json::to_string(&board).unwrap();
        assert!(json.starts_with(r#"{"scenario":{"dataset":"HVLM_Model","days":1456,"warmupDays":364,"seed":1}"#));
        assert!(json.contains(r#""queueTimeViolatedPercent":12.5"#));
        assert_eq!(serde_json::from_str::<Leaderboard>(&json).unwrap(), board);
    }
}
