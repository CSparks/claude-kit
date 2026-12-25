//! Which processes of a table are left over (hooks/lib/process-reaper.mjs and runaway.mjs): a shell watcher whose
//! parent is gone, and a runaway under a Bash-tool shell or a stuck kit hook. Pure: the table, Git Bash's own listing
//! and the clock come in.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use hook_file_rules::python_stdin::is_stdin_python_command_line;
use hook_session_rules::process_tree::{descendants_of, is_claude, tool_shells, Proc};
use hook_session_rules::stuck_hooks::{stuck_hooks, MIN_AGE_MS};
use regex::Regex;

pub const WATCHER_NAMES: [&str; 5] = ["tail", "grep", "egrep", "fgrep", "rg"];
const MIN_CPU_RATIO: f64 = 0.5;
const MS_PER_MIN: f64 = 60_000.0;
/// `ps -W` columns: PID PPID PGID WINPID TTY UID STIME COMMAND; STIME is `hh:mm:ss` (one word) or `Mon dd` (two).
const STIME_AT: usize = 6;
const MSYS_ROOT_PPID: u32 = 1;

static SPINNERS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u)^(?:python|pythonw|py|bash|sh|zsh)(?:[0-9]+(?:\.[0-9]+)*)?(?:\.exe)?$"));
static PYTHON: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u)^(?:python|pythonw|py)(?:[0-9]+(?:\.[0-9]+)*)?(?:\.exe)?$"));
static EXE_TOKEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[a-z0-9._-]+$"));
static BROKER: LazyLock<Regex> = LazyLock::new(|| pattern(r"broker\.mjs|scripts[\\/]broker[\\/]|target[\\/]broker"));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

/// A name or path as its file name, lower-cased, without `.exe`.
pub fn stem(name: &str) -> String {
    let lower = name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase();
    lower.strip_suffix(".exe").map_or_else(|| lower.clone(), str::to_string)
}

fn watched(name: &str) -> bool {
    WATCHER_NAMES.contains(&stem(name).as_str())
}

fn by_pid(table: &[Proc]) -> HashMap<u32, &Proc> {
    table.iter().map(|p| (p.pid, p)).collect()
}

/// Gone from the table, or running but started after the child (a reused pid).
fn parent_gone(known: &HashMap<u32, &Proc>, child: &Proc) -> bool {
    known.get(&child.ppid).is_none_or(|parent| parent.started_ms > child.started_ms)
}

pub fn has_watchers(table: &[Proc]) -> bool {
    table.iter().any(|p| watched(&p.name))
}

/// The orphaned watchers as (pid, name). `msys` is `ps -W`, which keeps the MSYS parent Windows hides behind
/// short-lived fork stubs: a live `tail | grep` pipeline has dead Win32 parents but a live MSYS shell. A watcher with
/// no MSYS parent falls back to its Win32 parent. With no `msys` (POSIX) the table alone decides and ppid 1 is dead.
pub fn orphan_watchers(table: &[Proc], msys: Option<&str>, self_pid: u32) -> Vec<(u32, String)> {
    let known = by_pid(table);
    let Some(listing) = msys else {
        let orphaned = table.iter().filter(|p| watched(&p.name) && p.pid != self_pid && (p.ppid == 1 || parent_gone(&known, p)));
        return orphaned.map(|p| (p.pid, stem(&p.name))).collect();
    };
    let rows: Vec<(u32, u32, u32, String)> = listing
        .lines()
        .skip(1)
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let command_at = STIME_AT + if words.get(STIME_AT)?.contains(':') { 1 } else { 2 };
            let number = |at: usize| words.get(at).and_then(|w| w.parse().ok());
            Some((number(0)?, number(1)?, number(3)?, words.get(command_at..)?.join(" ")))
        })
        .collect();
    let live: HashSet<u32> = rows.iter().map(|row| row.0).collect();
    rows.iter()
        .filter(|(.., winpid, command)| watched(command) && *winpid != self_pid)
        .filter(|(_, ppid, winpid, _)| {
            if *ppid > MSYS_ROOT_PPID {
                !live.contains(ppid)
            } else {
                known.get(winpid).is_some_and(|p| parent_gone(&known, p))
            }
        })
        .map(|(.., winpid, command)| (*winpid, stem(command)))
        .collect()
}

/// A runaway to end; the topmost of its tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Root {
    pub pid: u32,
    pub exe: String,
    pub reason: &'static str,
    pub age_min: i64,
    pub ratio: f64,
}

fn broker_owned(known: &HashMap<u32, &Proc>, process: &Proc) -> bool {
    let mut seen = HashSet::new();
    let mut current = Some(process);
    while let Some(held) = current.filter(|p| seen.insert(p.pid)) {
        if BROKER.is_match(&held.command) {
            return true;
        }
        current = known.get(&held.ppid).copied();
    }
    false
}

fn verdict(process: &Proc, now_ms: i64) -> Option<(&'static str, f64, f64)> {
    let age = now_ms as f64 - process.started_ms;
    if age < MIN_AGE_MS || is_claude(process) {
        return None;
    }
    let ratio = process.cpu_ms / age;
    if PYTHON.is_match(&process.name) && is_stdin_python_command_line(&process.command) {
        return Some(("stdin-python", ratio, age));
    }
    (SPINNERS.is_match(&process.name) && ratio > MIN_CPU_RATIO).then_some(("cpu", ratio, age))
}

/// The runaways of a table. `skip` names a process an exclusion keeps.
pub fn runaway_roots(table: &[Proc], now_ms: i64, self_pid: u32, skip: &dyn Fn(&str) -> bool) -> Vec<Root> {
    let known = by_pid(table);
    let mut flagged: Vec<(&Proc, &'static str, f64, f64)> = Vec::new();
    let mut flag = |process: &'_ Proc, reason: &'static str, ratio: f64, age: f64| {
        let Some(&process) = known.get(&process.pid) else { return };
        if process.pid != self_pid && !skip(&process.name) && !broker_owned(&known, process) {
            match flagged.iter_mut().find(|held| held.0.pid == process.pid) {
                Some(held) => *held = (process, reason, ratio, age),
                None => flagged.push((process, reason, ratio, age)),
            }
        }
    };
    for shell in tool_shells(table) {
        for process in descendants_of(table, shell.pid) {
            if let Some((reason, ratio, age)) = verdict(process, now_ms) {
                flag(process, reason, ratio, age);
            }
        }
    }
    for stuck in stuck_hooks(table, now_ms, self_pid) {
        let ratio = stuck.process.cpu_ms / stuck.age_ms;
        let reason = if stuck.orphaned { Some("orphaned-hook") } else { (ratio > MIN_CPU_RATIO).then_some("cpu") };
        if let Some(reason) = reason {
            flag(stuck.process, reason, ratio, stuck.age_ms);
        }
    }
    let ids: HashSet<u32> = flagged.iter().map(|held| held.0.pid).collect();
    let under_flagged = |process: &Proc| {
        let mut seen = HashSet::new();
        let mut current = known.get(&process.ppid);
        while let Some(held) = current.filter(|p| seen.insert(p.pid)) {
            if ids.contains(&held.pid) {
                return true;
            }
            current = known.get(&held.ppid);
        }
        false
    };
    flagged
        .iter()
        .filter(|held| !under_flagged(held.0))
        .map(|&(process, reason, ratio, age)| {
            let exe = stem(&process.name);
            let exe = if EXE_TOKEN.is_match(&exe) { exe } else { "unknown".to_string() };
            Root { pid: process.pid, exe, reason, age_min: (age / MS_PER_MIN).floor() as i64, ratio: (ratio * 100.0).round() / 100.0 }
        })
        .collect()
}
