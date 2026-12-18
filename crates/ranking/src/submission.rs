//! A strategy submitted through the repository's "Strategy" issue form.

use serde::Deserialize;
use smt2020::Strategy;

/// The issue as `gh issue view <number> --json number,author,body,updatedAt` gives it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub number: u64,
    pub author: Author,
    pub body: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct Author {
    pub login: String,
}

/// The longest name the leaderboard shows, in characters.
const NAME_LENGTH: usize = 60;

pub struct Submission {
    pub name: String,
    /// The strategy's JSON, kept as submitted.
    pub json: serde_json::Value,
    pub strategy: Strategy,
}

impl Submission {
    /// The strategy in the first fenced code block of the issue, where the
    /// issue form puts it; an error explains what is wrong with it.
    pub fn from_issue(issue: &Issue) -> Result<Submission, String> {
        let text = fenced_block(&issue.body).ok_or("The issue holds no strategy: put its JSON between ``` lines.")?;
        let json: serde_json::Value = serde_json::from_str(text).map_err(|error| format!("strategy: {error}"))?;
        let strategy = Strategy::from_json(text).map_err(|error| error.to_string())?;
        let name = json.get("name").and_then(serde_json::Value::as_str).unwrap_or_default();
        Ok(Submission { name: shown_name(name), json, strategy })
    }
}

/// The contents of the first block between lines starting with ```.
fn fenced_block(body: &str) -> Option<&str> {
    let fence = |line: &str| line.trim_start().starts_with("```");
    let mut lines = body.split_inclusive('\n');
    let mut start = 0;
    for line in lines.by_ref() {
        start += line.len();
        if fence(line) {
            break;
        }
    }
    let mut end = start;
    for line in lines {
        if fence(line) {
            return Some(&body[start..end]);
        }
        end += line.len();
    }
    None
}

/// The name on one line and at most [`NAME_LENGTH`] characters long.
fn shown_name(name: &str) -> String {
    let line: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let name: String = line.trim().chars().take(NAME_LENGTH).collect();
    if name.is_empty() { "Unnamed".to_owned() } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(body: &str) -> Issue {
        Issue {
            number: 7,
            author: Author { login: "player".to_owned() },
            body: body.to_owned(),
            updated_at: "2026-12-18T10:00:00Z".to_owned(),
        }
    }

    #[test]
    fn reads_the_strategy_the_issue_form_writes() {
        let body = "### Strategy\n\n```json\n{ \"name\": \"Hot\\tlots\", \"nodes\": [], \"keys\": [{ \"by\": \"priority\" }] }\n```\n";
        let submission = Submission::from_issue(&issue(body)).unwrap();
        assert_eq!(submission.name, "Hot lots");
        assert_eq!(submission.json["keys"][0]["by"], "priority");
        assert!(!submission.strategy.is_empty());
    }

    #[test]
    fn explains_what_cannot_be_ranked() {
        let refusal = |body: &str| Submission::from_issue(&issue(body)).err().unwrap();
        assert_eq!(refusal("no strategy here"), "The issue holds no strategy: put its JSON between ``` lines.");
        assert_eq!(
            refusal("```\n{ \"nodes\": [], \"keys\": [{ \"by\": \"queue_lots\" }] }\n```"),
            "strategy: key 1 reads the free tool, which is the same for every lot"
        );
        assert!(refusal("```json\n{ \"keys\": \n```").starts_with("strategy: EOF while parsing"));
    }

    #[test]
    fn shows_names_on_one_short_line() {
        assert_eq!(shown_name("  "), "Unnamed");
        assert_eq!(shown_name("a\nb"), "a b");
        assert_eq!(shown_name(&"x".repeat(80)).len(), NAME_LENGTH);
    }
}
