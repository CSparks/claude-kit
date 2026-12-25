//! JavaScript hook processes that outlived their call (hooks/lib/stuck-hooks.mjs): node running `compat-run.mjs` past
//! `MIN_AGE_MS`. They are named, never ended. A Rust check is no process: one that hangs is a thread of the service,
//! which files it as past its limit.

use std::sync::LazyLock;

use regex::Regex;

use crate::process_tree::{by_pid, parent_of, start_known, Proc};

pub const MIN_AGE_MS: f64 = 5.0 * 60.0 * 1000.0;

static HOOK_LAUNCHER: LazyLock<Regex> = LazyLock::new(|| {
    let launched = r#"(?i)^(?:"[^"]*[\\/]node(?:\.exe)?"|"?(?:\S*[\\/])?node(?:\.exe)?"?)\s+(?:"[^"]*[\\/]compat-run\.mjs"|(?:\S*[\\/])?compat-run\.mjs)(?:\s|$)"#;
    Regex::new(launched).expect("a fixed pattern")
});
const MS_PER_MIN: f64 = 60_000.0;
const MS_PER_S: f64 = 1000.0;
const LISTED: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct Stuck<'a> {
    pub process: &'a Proc,
    pub age_ms: f64,
    /// The parent is gone, or its pid was reused.
    pub orphaned: bool,
}

pub fn stuck_hooks(table: &[Proc], now_ms: i64, self_pid: u32) -> Vec<Stuck<'_>> {
    let known = by_pid(table);
    table
        .iter()
        .filter(|p| HOOK_LAUNCHER.is_match(&p.command) && p.pid != self_pid && start_known(p) && now_ms as f64 - p.started_ms >= MIN_AGE_MS)
        .map(|process| Stuck {
            process,
            age_ms: now_ms as f64 - process.started_ms,
            orphaned: parent_of(&known, process).is_ok_and(|parent| parent.is_none()),
        })
        .collect()
}

fn without_exe(name: &str) -> &str {
    let cut = name.len().checked_sub(4).filter(|&at| name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(".exe"));
    cut.map_or(name, |at| &name[..at])
}

fn describe(stuck: &Stuck) -> String {
    let p = stuck.process;
    format!(
        "pid {} {} {} min old, {} s cpu{}",
        p.pid,
        without_exe(&p.name),
        (stuck.age_ms / MS_PER_MIN).floor(),
        (p.cpu_ms / MS_PER_S).round(),
        if stuck.orphaned { ", parent gone" } else { "" }
    )
}

/// One housekeeping line naming each, `None` when nothing is stuck.
pub fn stuck_hooks_line(table: &[Proc], now_ms: i64, self_pid: u32) -> Option<String> {
    let stuck = stuck_hooks(table, now_ms, self_pid);
    if stuck.is_empty() {
        return None;
    }
    let more = if stuck.len() > LISTED { format!(" (+{} more)", stuck.len() - LISTED) } else { String::new() };
    let named = stuck.iter().take(LISTED).map(describe).collect::<Vec<_>>().join("; ");
    Some(format!("STUCK KIT HOOKS: {named}{more}. A hook ends in seconds. Nothing ends these: stop them by hand."))
}
