//! When each agent definition was first committed, written into the copy: it is no repository, and the check of agent
//! dispatches reads the list there and starts no git.

use std::fs;
use std::sync::LazyLock;

use kit_base::Env;
use regex::Regex;
use serde_json::{Map, Value};

use crate::children::git;
use crate::places::join;

const FILE: &str = "agents-added.json";

/// The agents of a git log that prints, newest first, a commit's time and then the files it added, with the time of the
/// oldest addition.
fn dates(log: &str) -> Map<String, Value> {
    static DEFINITION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^agents/([A-Za-z0-9_-]+)\.md$").unwrap_or_else(|error| unreachable!("fixed pattern: {error}")));
    let mut dates = Map::new();
    let mut at = 0u64;
    for line in log.split('\n') {
        if let Ok(seconds) = line.parse() {
            at = seconds;
        } else if let Some(found) = DEFINITION.captures(line) {
            dates.insert(found[1].to_string(), at.into());
        }
    }
    dates
}

/// Writes the list of `commit` into its export `dest`.
pub fn write(repo: &str, commit: &str, dest: &str, env: &Env) -> Result<(), String> {
    let log = git(repo, &["log", "--diff-filter=A", "--no-renames", "--format=%ct", "--name-only", commit, "--", "agents"], env)?;
    let file = join(&[dest, FILE]);
    fs::write(&file, format!("{}\n", Value::Object(dates(&log)))).map_err(|why| format!("{file} cannot be written: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_has_the_time_of_its_first_addition_and_nothing_else_is_one() {
        let log = "300\n\nagents/a.md\nagents/b-c.md\n200\n\nagents/deep/d.md\nagents/notes.txt\n100\n\nagents/a.md\n";
        assert_eq!(Value::Object(dates(log)).to_string(), r#"{"a":100,"b-c":300}"#);
        assert_eq!(Value::Object(dates("")).to_string(), "{}");
    }
}
