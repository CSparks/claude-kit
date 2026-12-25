//! What a sweep makes of the process table. Pure: the table, the shells' own links and the clock come in.
//!
//! A process is ended only when all of this holds: the environment it was started with names the Claude whose command
//! started it, that Claude is gone, and it is one of the two leftovers looked for. A watcher (`tail`, `grep`) whose
//! shell is gone and whose shell call left nothing but watchers; or, below a Bash-tool shell that outlived its Claude, a
//! python waiting for a program on stdin or a python or shell that spins. Whatever looks left over but fails one of the
//! rest is named and left alone.

use std::sync::LazyLock;

use hook_file_rules::python_stdin::is_stdin_python_command_line;
use hook_session_rules::machine::{with_links, Link};
use hook_session_rules::process_tree::{ancestors, by_pid, is_tool_shell, never_ended, parent_of, start_known, stem, tree_to_end, Proc};
use regex::Regex;

pub const MIN_AGE_MS: f64 = 5.0 * 60.0 * 1000.0;
const WATCHER_NAMES: [&str; 5] = ["tail", "grep", "egrep", "fgrep", "rg"];
const MIN_CPU_RATIO: f64 = 0.5;

static SPINNER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:(?:python|pythonw|py)[0-9.]*|bash|sh|zsh)$"));
static PYTHON: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:python|pythonw|py)[0-9.]*$"));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Watcher,
    StdinPython,
    Spinner,
}

impl Kind {
    /// The name its kit ticket carries.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Watcher => "watcher",
            Kind::StdinPython => "stdin-python",
            Kind::Spinner => "cpu",
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Kind::Watcher => "a watcher whose shell had ended",
            Kind::StdinPython => "a python waiting for its program on stdin",
            Kind::Spinner => "over half a processor core since it started",
        }
    }
}

/// A process that looks left over: its tree to end, children first, or why it is left alone.
#[derive(Clone, Debug, PartialEq)]
pub struct Decided {
    pub process: Proc,
    pub kind: Kind,
    pub tree: Result<Vec<Proc>, String>,
}

/// The processes worth asking the shells about, by name, age and load, oldest first. Mostly none.
pub fn suspects(table: &[Proc], now_ms: i64) -> Vec<(&Proc, Kind)> {
    let kind = |p: &Proc| {
        let age = now_ms as f64 - p.started_ms;
        let name = stem(&p.name);
        if !start_known(p) || age < MIN_AGE_MS {
            None
        } else if WATCHER_NAMES.contains(&name.as_str()) {
            Some(Kind::Watcher)
        } else if PYTHON.is_match(&name) && is_stdin_python_command_line(&p.command) {
            Some(Kind::StdinPython)
        } else {
            (SPINNER.is_match(&name) && p.cpu_ms / age > MIN_CPU_RATIO).then_some(Kind::Spinner)
        }
    };
    let mut found: Vec<(&Proc, Kind)> = table.iter().filter_map(|p| Some((p, kind(p)?))).collect();
    found.sort_by(|a, b| a.0.started_ms.total_cmp(&b.0.started_ms));
    found
}

/// Everything known of one moment, judged from the process `self_pid`.
struct Seen<'a> {
    table: &'a [Proc],
    links: &'a [Link],
    claude_of: &'a dyn Fn(u32) -> u32,
    self_pid: u32,
}

impl Seen<'_> {
    /// `None` for a process that is in use or that no Claude started.
    fn judge(&self, process: &Proc, kind: Kind) -> Option<Result<Vec<Proc>, String>> {
        let link = self.links.iter().find(|l| l.pid == process.pid);
        let claude = link.map(|l| l.claude).filter(|c| *c != 0).unwrap_or_else(|| (self.claude_of)(process.pid));
        if claude == 0 || (kind == Kind::Watcher && self.watcher_in_use(process, link)) {
            return None;
        }
        Some(self.tree_of(process, kind, claude, link))
    }

    fn watcher_in_use(&self, process: &Proc, link: Option<&Link>) -> bool {
        link.is_some_and(|l| l.parent != 0) || !matches!(parent_of(&by_pid(self.table), process), Ok(None))
    }

    fn tree_of(&self, process: &Proc, kind: Kind, claude: u32, link: Option<&Link>) -> Result<Vec<Proc>, String> {
        let known = by_pid(self.table);
        // Whatever holds the pid now is that Claude unless it started later than the process Claude started.
        if known.get(&claude).is_some_and(|c| !start_known(c) || c.started_ms <= process.started_ms) {
            return Err(format!("the Claude that started it ({claude}) is still running"));
        }
        if kind == Kind::Watcher {
            let session = link.map(|l| l.session).filter(|s| *s != 0).ok_or("the shell call it came from is not known")?;
            let others = self.links.iter().filter(|l| l.session == session && l.pid != process.pid);
            if let Some(other) = others.filter(|l| !known.get(&l.pid).is_some_and(|p| WATCHER_NAMES.contains(&stem(&p.name).as_str()))).next() {
                return Err(format!("process {} of the same shell call still runs and may read it", other.pid));
            }
        } else {
            let above = ancestors(&known, process)?;
            if let Some(why) = above.iter().find_map(|p| never_ended(p)) {
                return Err(format!("it runs below {why}"));
            }
            if !is_tool_shell(above.last().copied().unwrap_or(process)) {
                return Err("no Bash-tool shell is above it, so it may have been left running on purpose".to_string());
            }
        }
        let root = known.get(&process.pid).ok_or("it is not in the process table")?;
        Ok(tree_to_end(self.table, root, self.self_pid)?.into_iter().cloned().collect())
    }
}

/// Every suspect that is a leftover, with its verdict; one inside a tree already to be ended is not repeated.
pub fn decide(table: &[Proc], links: &[Link], claude_of: &dyn Fn(u32) -> u32, now_ms: i64, self_pid: u32) -> Vec<Decided> {
    let linked = with_links(table, links);
    let seen = Seen { table: &linked, links, claude_of, self_pid };
    let mut decided: Vec<Decided> = Vec::new();
    for (process, kind) in suspects(&linked, now_ms) {
        if decided.iter().any(|d| d.tree.as_ref().is_ok_and(|tree| tree.iter().any(|p| p.pid == process.pid))) {
            continue;
        }
        if let Some(tree) = seen.judge(process, kind) {
            decided.push(Decided { process: process.clone(), kind, tree });
        }
    }
    decided
}
