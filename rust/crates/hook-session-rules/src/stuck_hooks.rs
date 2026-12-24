//! Kit hook processes that outlived their call (hooks/lib/stuck-hooks.mjs). A hook lives for seconds, so one whose
//! command line holds `compat-run.mjs` past `MIN_AGE_MS` is stuck.

use crate::process_tree::{by_pid, is_claude, Proc};

pub const MIN_AGE_MS: f64 = 5.0 * 60.0 * 1000.0;

const HOOK_LAUNCHER: &str = "compat-run.mjs";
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
        .filter(|p| p.command.contains(HOOK_LAUNCHER) && !is_claude(p) && p.pid != self_pid && now_ms as f64 - p.started_ms >= MIN_AGE_MS)
        .map(|process| Stuck {
            process,
            age_ms: now_ms as f64 - process.started_ms,
            orphaned: known.get(&process.ppid).is_none_or(|parent| parent.started_ms > process.started_ms),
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
    Some(format!("STUCK KIT HOOKS: {named}{more}. A hook ends in seconds; the orphan reaper ends the ones whose parent is gone or that spin, and the rest need a manual stop."))
}
