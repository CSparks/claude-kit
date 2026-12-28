//! The process table and which tree of it may be ended (hooks/lib/process-tree.mjs). A tree is ended whole or not at
//! all: one process in it that is never ended, or whose start time is not known, keeps all of it.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_base::runner::{run_program, Ending, Program};
use kit_base::Env;
use regex::Regex;

use crate::machine;

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

static SHELL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:bash|sh|zsh)$"));
static HOST_SHELL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:cmd|powershell|pwsh)$"));
/// What the Bash tool's own command lines hold: the sourced snapshot, or the reader of a command sent on stdin.
static TOOL_SHELL: LazyLock<Regex> = LazyLock::new(|| pattern(r"shell-snapshots[\\/]snapshot-|__CLAUDE_MARK_PATH"));
static STAYS_OPEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\s(?:-noexit|/k)(?:\s|$)"));
static CLAUDE_SCRIPT: LazyLock<Regex> = LazyLock::new(|| pattern(r"claude-code[\\/]+cli\.m?js"));
static BUILD_QUEUE: LazyLock<Regex> = LazyLock::new(|| pattern(r"broker\.mjs|scripts[\\/]broker[\\/]|target[\\/]broker"));
static OWN_PROGRAMS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"^(?:explorer|code|code - insiders|cursor|windsurf|zed|devenv|notepad|notepad\+\+|sublime_text|idea(?:64)?|rustrover(?:64)?|vim?|nvim|emacs|nano|windowsterminal|openconsole|mintty|alacritty|wezterm(?:-gui)?|kitty|konsole|gnome-terminal.*|xterm|terminal|iterm2|tmux.*|screen|sshd?|herdr-core|codex)$",
    )
});

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    /// 0 when the system would not say.
    pub started_ms: f64,
    pub cpu_ms: f64,
    pub command: String,
}

/// The standard output of a program that exits 0 inside `limit_ms`, else why there is none.
pub(crate) fn output_of(program: &str, args: &[&str], cwd: &str, env: &Env, limit_ms: u64) -> Result<String, String> {
    let ran = run_program(&Program { program, args, cwd, env, stdin: None, limit_ms: Some(limit_ms) });
    match ran.ending {
        Ending::Exited(Some(0)) => Ok(String::from_utf8_lossy(&ran.stdout).into_owned()),
        Ending::Exited(code) => Err(format!("{program} failed with exit {}", code.map_or("by signal".to_string(), |c| c.to_string()))),
        Ending::TimedOut => Err(format!("{program} was ended: it ran past {limit_ms} ms")),
        Ending::NotStarted(kind) => Err(format!("{program} did not start: {}", std::io::Error::from(kind))),
    }
}

/// The machine's processes, read through system calls. Starts no program.
pub fn process_table(_now_ms: i64, _cwd: &str, _env: &Env) -> Result<Vec<Proc>, String> {
    machine::table()
}

/// A name or path as its file name, lower-cased, without `.exe`.
pub fn stem(name: &str) -> String {
    let lower = name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase();
    lower.strip_suffix(".exe").map_or_else(|| lower.clone(), str::to_string)
}

pub fn is_claude(process: &Proc) -> bool {
    stem(&process.name) == "claude" || CLAUDE_SCRIPT.is_match(&process.command)
}

/// A shell Claude's Bash tool started, by its command line.
pub fn is_tool_shell(process: &Proc) -> bool {
    SHELL.is_match(&stem(&process.name)) && TOOL_SHELL.is_match(&process.command)
}

/// A shell someone types in: one that stays open, or was given nothing to run. An unreadable command line counts.
fn opened_by_hand(process: &Proc) -> bool {
    let name = stem(&process.name);
    if !(SHELL.is_match(&name) || HOST_SHELL.is_match(&name)) || is_tool_shell(process) {
        return false;
    }
    // The program itself may be a quoted path with spaces.
    let line = process.command.trim();
    let args = line.strip_prefix('"').and_then(|rest| rest.split_once('"')).map_or_else(|| line.split_once(' ').map_or("", |cut| cut.1), |cut| cut.1);
    STAYS_OPEN.is_match(&process.command) || args.split_whitespace().all(|word| word.starts_with('-'))
}

/// Why a process is never ended, whoever started it.
pub fn never_ended(process: &Proc) -> Option<&'static str> {
    let name = stem(&process.name);
    if is_claude(process) {
        Some("a Claude process")
    } else if name == "hook-service" {
        Some("a hook service")
    } else if name == "kit-build" || BUILD_QUEUE.is_match(&process.command) {
        Some("a build queue process")
    } else if OWN_PROGRAMS.is_match(&name) {
        Some("a terminal, an editor or the desktop")
    } else {
        opened_by_hand(process).then_some("a shell opened by hand")
    }
}

pub fn start_known(process: &Proc) -> bool {
    process.started_ms.is_finite() && process.started_ms > 0.0
}

/// Windows leaves a gone parent's pid on the child and gives that pid out again: a parent started no later than its child.
fn is_parent(parent: &Proc, child: &Proc) -> bool {
    parent.pid == child.ppid && parent.pid != child.pid && start_known(parent) && start_known(child) && parent.started_ms <= child.started_ms
}

pub fn by_pid(table: &[Proc]) -> HashMap<u32, &Proc> {
    table.iter().map(|p| (p.pid, p)).collect()
}

/// The live parent, `None` when it is gone. `Err` when the start times cannot tell.
pub fn parent_of<'a>(known: &HashMap<u32, &'a Proc>, child: &Proc) -> Result<Option<&'a Proc>, String> {
    match known.get(&child.ppid).copied().filter(|p| p.pid != child.pid && p.pid != 0) {
        Some(parent) if !start_known(parent) || !start_known(child) => Err(format!("the start time of {} or its parent {} is not known", child.pid, parent.pid)),
        parent => Ok(parent.filter(|p| is_parent(p, child))),
    }
}

/// The live processes above `process`, nearest first, and why the line stops short when a start time is hidden.
fn line_above<'a>(known: &HashMap<u32, &'a Proc>, process: &Proc) -> (Vec<&'a Proc>, Option<String>) {
    let mut line: Vec<&Proc> = Vec::new();
    loop {
        match parent_of(known, line.last().copied().unwrap_or(process)) {
            Ok(Some(above)) if above.pid != process.pid && !line.iter().any(|held| held.pid == above.pid) => line.push(above),
            Ok(_) => return (line, None),
            Err(why) => return (line, Some(why)),
        }
    }
}

/// Every live process above `process`, nearest first.
pub fn ancestors<'a>(known: &HashMap<u32, &'a Proc>, process: &Proc) -> Result<Vec<&'a Proc>, String> {
    let (line, stopped) = line_above(known, process);
    stopped.map_or(Ok(line), Err)
}

/// Every process below `root`, parents before their children.
pub fn descendants_of<'a>(table: &'a [Proc], root: &Proc) -> Vec<&'a Proc> {
    let mut children: HashMap<u32, Vec<&Proc>> = HashMap::new();
    for process in table {
        children.entry(process.ppid).or_default().push(process);
    }
    let mut seen = HashSet::from([root.pid]);
    let mut found: Vec<&Proc> = Vec::new();
    let mut at = 0;
    let mut parent = root;
    loop {
        found.extend(children.get(&parent.pid).into_iter().flatten().filter(|child| is_parent(parent, child) && seen.insert(child.pid)));
        let Some(&next) = found.get(at) else { return found };
        parent = next;
        at += 1;
    }
}

/// `root` and all below it, children first, when every one of them may be ended; else why none is.
pub fn tree_to_end<'a>(table: &'a [Proc], root: &'a Proc, self_pid: u32) -> Result<Vec<&'a Proc>, String> {
    let known = by_pid(table);
    let me = known.get(&self_pid).ok_or("the process table does not list the process that reads it")?;
    let (above_me, _) = line_above(&known, me);
    let mut tree = vec![root];
    tree.extend(descendants_of(table, root));
    for process in &tree {
        let why = if !start_known(process) {
            Some("a process whose start time is not known")
        } else if process.pid == self_pid || above_me.iter().any(|p| p.pid == process.pid) {
            Some("this service or a process above it")
        } else {
            never_ended(process)
        };
        if let Some(why) = why {
            return Err(format!("its tree holds {why} ({} {})", stem(&process.name), process.pid));
        }
    }
    // A child whose start time is hidden is not followed, so the tree cannot be told whole.
    if let Some(hidden) = table.iter().find(|p| !start_known(p) && tree.iter().any(|held| held.pid == p.ppid)) {
        return Err(format!("the start time of {} below it is not known", hidden.pid));
    }
    tree.reverse();
    Ok(tree)
}

/// Ends `tree` in its order through `end`, which reads each start time again and gives false for one already gone.
/// The count ended, and why others were not.
pub fn end_all(tree: &[&Proc], end: &mut dyn FnMut(&Proc) -> Result<bool, String>) -> (usize, Vec<String>) {
    let (mut ended, mut failed) = (0, Vec::new());
    for process in tree {
        match end(process) {
            Ok(done) => ended += usize::from(done),
            Err(why) => failed.push(format!("{} {}: {why}", stem(&process.name), process.pid)),
        }
    }
    (ended, failed)
}

#[cfg(test)]
mod tests;
