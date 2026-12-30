//! Lock files a dead git left in a repo's `.git` (hooks/lib/git-locks.mjs). They are named, never removed. The files
//! are read on the way; only when an old one is there is the process table asked, as a background fact. No program starts.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use hook_session_rules::process_tree::{process_table, stem, Proc};
use kit_background_facts::{pending, Kind};
use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_broker::lock::pid_alive;

use crate::facts::lines_of;
use crate::Ctx;

const LOCKS: Kind = Kind { name: "orient-git-locks", stale_after_ms: 5 * MINUTE_MS, limit_ms: 30_000 };
const LOCKS_TITLE: &str = "OLD GIT LOCKS";
const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;
const MIN_AGE_MS: i64 = 10 * MINUTE_MS;
/// Process start times and file times come from different clocks and roundings.
const CLOCK_SLACK_MS: i64 = 5_000;
const MODULE_DEPTH: usize = 4;
const SHOWN: usize = 6;
/// The file watcher runs for days and holds no lock.
const HOLDS_NO_LOCK: &str = "fsmonitor--daemon";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

pub struct Lock {
    pub path: String,
    pub mtime_ms: i64,
}

fn git_dir(root: &str) -> Option<String> {
    let dot = join(&[root, ".git"]);
    if local_files::metadata(&dot).ok()?.is_dir() {
        return Some(dot);
    }
    let text = local_files::read_text(&dot).ok()?;
    let target = text.lines().find_map(|line| line.strip_prefix("gitdir:"))?.trim();
    (!target.is_empty()).then(|| jspath::resolve(Style::native(), root, &[target])).filter(|dir| local_files::stays_local(dir))
}

fn locks_in(dir: &str, deep: bool, now: i64, out: &mut Vec<Lock>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = join(&[dir, &name]);
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            if deep {
                locks_in(&path, deep, now, out);
            }
        } else if name.ends_with(".lock") {
            let at = fs::metadata(&path).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            let Some(mtime_ms) = at.map(|t| t.as_millis() as i64) else { continue };
            if now - mtime_ms >= MIN_AGE_MS {
                out.push(Lock { path, mtime_ms });
            }
        }
    }
}

/// A submodule's git dir is the folder under `modules/` that holds a HEAD; its name may contain slashes.
fn module_dirs(dir: &str, depth: usize, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
        let path = join(&[dir, &entry.file_name().to_string_lossy()]);
        if Path::new(&join(&[&path, "HEAD"])).exists() {
            out.push(path.clone());
            module_dirs(&join(&[&path, "modules"]), depth.saturating_sub(1), out);
        } else if depth > 1 {
            module_dirs(&path, depth - 1, out);
        }
    }
}

/// The lock files of `root` old enough to be suspect.
pub fn old_locks(root: &str, now: i64) -> Vec<Lock> {
    let Some(dir) = git_dir(root) else { return Vec::new() };
    let mut dirs = vec![dir.clone()];
    module_dirs(&join(&[&dir, "modules"]), MODULE_DEPTH, &mut dirs);
    let mut out = Vec::new();
    for dir in dirs {
        locks_in(&dir, false, now, &mut out);
        locks_in(&join(&[&dir, "refs"]), true, now, &mut out);
    }
    out
}

fn age(ms: i64) -> String {
    if ms >= DAY_MS {
        format!("{} days", ms / DAY_MS)
    } else if ms >= HOUR_MS {
        format!("{} hours", ms / HOUR_MS)
    } else {
        format!("{} minutes", ms / MINUTE_MS)
    }
}

/// The banner for the locks no git process of `live` can hold: one that started early enough to have made a lock may
/// still be writing it.
pub fn stale_lines(root: &str, mut old: Vec<Lock>, live: &[Proc], now: i64) -> Vec<String> {
    // A process with no start time counts as early, unless it has exited and is only still listed.
    let running = |p: &&Proc| p.started_ms > 0.0 || pid_alive(i64::from(p.pid));
    let git: Vec<&Proc> = live.iter().filter(|p| stem(&p.name).starts_with("git") && !p.command.contains(HOLDS_NO_LOCK)).filter(running).collect();
    old.retain(|lock| !git.iter().any(|p| p.started_ms <= (lock.mtime_ms + CLOCK_SLACK_MS) as f64));
    if old.is_empty() {
        return Vec::new();
    }
    old.sort_by_key(|lock| jspath::basename(Style::native(), &lock.path) != "index.lock");
    let mut lines = vec![format!(
        "!! STALE GIT LOCK: {} lock file(s) in {root} that no running git process can hold. An index.lock blocks staging and committing. Look at each, confirm git is idle, then delete that one file by name:",
        old.len()
    )];
    lines.extend(old.iter().take(SHOWN).map(|lock| format!("  {} ({} old)", lock.path, age(now - lock.mtime_ms))));
    if old.len() > SHOWN {
        lines.push(format!("  and {} more", old.len() - SHOWN));
    }
    lines
}

/// The lock banners of one repo. A process table that cannot be read says nothing about who holds a lock.
pub fn lines(ctx: &Ctx, root: &str) -> Vec<String> {
    if old_locks(root, ctx.call.clock.now_ms).is_empty() {
        return Vec::new();
    }
    let found = lines_of(ctx, &LOCKS, root, LOCKS_TITLE, |run| {
        let live = process_table(run.now_ms, &run.repo, &run.env).ok()?;
        Some(stale_lines(&run.repo, old_locks(&run.repo, run.now_ms), &live, run.now_ms))
    });
    found.map_or_else(|| vec![pending(LOCKS_TITLE)], |(lines, _)| lines)
}
