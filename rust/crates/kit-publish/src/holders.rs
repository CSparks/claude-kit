//! Which published copies something still runs from. Doubt keeps a copy.

use std::collections::HashSet;

use kit_base::iso_time::date_parse;
use kit_base::jspath::{self, Style};
use kit_base::runtime_path::is_sealed_copy_name;
use kit_base::{command_lines, Clock, Env};
use kit_broker::config::root_lane_lock;
use kit_broker::lock::{hostname, pid_alive, read_lock};
use kit_store::registry::{read_registry, registry_path};
use kit_store::runtime_pin::live_users;
use serde_json::Value;

use crate::places::{exists, join, Copy};

/// The locks of the brokers that run for the registered checkouts.
fn broker_locks(env: &Env) -> Result<Vec<Value>, String> {
    let path = registry_path(env);
    let registry = read_registry(&path);
    if registry.unreadable {
        return Err(format!("{path}, which names the checkouts with a broker, cannot be read"));
    }
    let roots = registry.projects.values().filter_map(Value::as_str).filter(|root| exists(&join(&[root, ".ai"])));
    let runs = |lock: &Value| lock["host"] == *hostname() && lock["pid"].as_i64().is_some_and(pid_alive);
    Ok(roots.filter_map(|root| read_lock(&root_lane_lock(root))).filter(runs).collect())
}

/// The copies a running broker was loaded from: the one its lock names, else the newest from before it started.
pub fn of_brokers(copies: &[Copy], env: &Env) -> Result<HashSet<String>, String> {
    let offset = Clock::system().utc_offset_secs;
    let loaded_from = |lock: &Value| {
        if let Some(sha) = lock["runtime"].as_str().filter(|sha| is_sealed_copy_name(sha)) {
            return Some(sha.to_string());
        }
        let started = date_parse(lock["ts"].as_str()?, offset)?;
        copies.iter().find(|copy| copy.changed_ms <= started).map(|copy| copy.sha.clone())
    };
    Ok(broker_locks(env)?.iter().filter_map(loaded_from).collect())
}

/// The command line and the program file of every running process, `None` when they cannot be listed.
pub fn running() -> Option<Vec<String>> {
    let mut lines = command_lines::every()?;
    lines.extend(command_lines::program_files()?);
    Some(lines)
}

/// Whether one of `lines` names the copy `sha` of `runtime`. The folders above the runtime folder are not compared: a line
/// may write them in short, or through a link.
pub fn names(lines: &[String], runtime: &str, sha: &str) -> bool {
    let copy = format!("/{}/{sha}", jspath::basename(Style::native(), runtime)).to_lowercase();
    lines.iter().any(|line| {
        let line = jspath::slashed(line).to_lowercase();
        line.match_indices(&copy).any(|(at, _)| !line[at + copy.len()..].starts_with(|next: char| next.is_ascii_alphanumeric()))
    })
}

/// Whether a running process left its mark in the copy.
pub fn has_mark(copy: &str) -> bool {
    !live_users(copy, &|pid| pid_alive(i64::from(pid))).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_names_a_copy_by_any_spelling_of_the_way_there_and_no_other_copy() {
        let named = |line: &str| names(&[line.to_string()], r"C:\Users\A B\.claude\claude-kit-runtime", "abc1234");
        for line in [
            r"node C:\Users\A B\.claude\claude-kit-runtime\abc1234\scripts\q.mjs",
            "node /c/users/a b/.claude/claude-kit-runtime/ABC1234/scripts/q.mjs",
            r#""C:\Users\AB~1\.claude\claude-kit-runtime\abc1234\bin\hook-service.exe" --root x"#,
            r#"x --root "C:\Users\A B\.claude\claude-kit-runtime\abc1234""#,
            r"x --root C:\Users\A B\.claude\claude-kit-runtime\abc1234",
        ] {
            assert!(named(line), "{line}");
        }
        for line in [r"node C:\Users\A B\.claude\claude-kit-runtime\abc12345\q.mjs", r"node C:\Users\A B\.claude\other\abc1234\q.mjs", "git show abc1234"] {
            assert!(!named(line), "{line}");
        }
    }

    #[test]
    fn the_running_processes_name_this_one() {
        let own = jspath::slashed(&std::env::current_exe().unwrap().to_string_lossy()).to_lowercase();
        assert!(running().unwrap().iter().any(|line| jspath::slashed(line).to_lowercase().contains(&own)), "{own}");
    }
}
