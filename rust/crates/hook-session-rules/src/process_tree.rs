//! The process table and the Bash-tool shell subtrees in it (hooks/lib/process-tree.mjs). A claude process is never a
//! root, never a descendant, never ended.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_base::exec::TOOL_LIMIT_MS;
use kit_base::runner::{run_program, Ending, Program};
use kit_base::{jstext, Env};
use regex::Regex;

const FILETIME_PER_MS: f64 = 10_000.0;
const FILETIME_EPOCH_MS: f64 = 11_644_473_600_000.0;
const SECONDS_PER_UNIT: [f64; 3] = [1.0, 60.0, 3600.0];
const SECONDS_PER_DAY: f64 = 86_400.0;
const MS_PER_S: f64 = 1000.0;
const QUERY_LIMIT_MS: u64 = 40_000;
const WIN_SCRIPT: &str = "foreach ($x in Get-CimInstance Win32_Process) { \"$($x.ProcessId)`t$($x.ParentProcessId)`t$($x.Name)`t$($x.CreationDate.ToFileTimeUtc())`t$($x.UserModeTime + $x.KernelModeTime)`t$($x.CommandLine)\" }";

static SHELL_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i-u)^(?:bash|sh|zsh)(?:\.exe)?$").expect("a fixed pattern"));
static CLAUDE_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i-u)^claude(?:\.exe)?$").expect("a fixed pattern"));
static SNAPSHOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"shell-snapshots[\\/]snapshot-bash-").expect("a fixed pattern"));

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub started_ms: f64,
    pub cpu_ms: f64,
    pub command: String,
}

fn number(text: Option<&str>) -> f64 {
    match text.map(jstext::trim) {
        Some("") => 0.0,
        Some(value) => value.parse().unwrap_or(f64::NAN),
        None => f64::NAN,
    }
}

/// The rows of the Windows query: six tab-separated fields, the command line last.
pub(crate) fn parse_windows(out: &str) -> Vec<Proc> {
    out.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut fields = line.splitn(6, '\t');
            let (pid, ppid) = (number(fields.next()) as u32, number(fields.next()) as u32);
            let name = fields.next().unwrap_or("").to_string();
            let started_ms = number(fields.next()) / FILETIME_PER_MS - FILETIME_EPOCH_MS;
            let cpu_ms = number(fields.next()) / FILETIME_PER_MS;
            Proc { pid, ppid, name, started_ms, cpu_ms, command: fields.next().unwrap_or("").to_string() }
        })
        .collect()
}

/// `ps` `[[dd-]hh:]mm:ss` as seconds.
fn seconds(text: &str) -> f64 {
    let (days, clock) = match text.split_once('-') {
        Some((days, rest)) => (number(Some(days)), rest.split('-').next().unwrap_or("")),
        None => (0.0, text),
    };
    let parts = clock.split(':').rev().enumerate();
    days * SECONDS_PER_DAY + parts.map(|(i, part)| number(Some(part)) * SECONDS_PER_UNIT.get(i).copied().unwrap_or(f64::NAN)).sum::<f64>()
}

/// The rows of `ps -eo pid=,ppid=,etime=,time=,comm=,args=`.
pub(crate) fn parse_posix(out: &str, now_ms: i64) -> Vec<Proc> {
    out.split('\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut words = line.split(jstext::is_space).filter(|word| !word.is_empty());
            let (pid, ppid) = (number(words.next()) as u32, number(words.next()) as u32);
            let (etime, time) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
            let name = words.next().unwrap_or("").to_string();
            Proc { pid, ppid, name, started_ms: now_ms as f64 - seconds(etime) * MS_PER_S, cpu_ms: seconds(time) * MS_PER_S, command: words.collect::<Vec<_>>().join(" ") }
        })
        .collect()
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

/// Starts one program. An `Err` is where the JavaScript throws.
pub fn process_table(now_ms: i64, cwd: &str, env: &Env) -> Result<Vec<Proc>, String> {
    let out = if env.is_windows() {
        output_of("powershell", &["-NoProfile", "-NonInteractive", "-Command", WIN_SCRIPT], cwd, env, QUERY_LIMIT_MS)
    } else {
        output_of("ps", &["-eo", "pid=,ppid=,etime=,time=,comm=,args="], cwd, env, QUERY_LIMIT_MS)
    }?;
    Ok(if env.is_windows() { parse_windows(&out) } else { parse_posix(&out, now_ms) })
}

pub fn is_claude(process: &Proc) -> bool {
    CLAUDE_NAME.is_match(&process.name)
}

/// bash, sh or zsh sourcing a shell snapshot.
pub fn tool_shells(table: &[Proc]) -> Vec<&Proc> {
    table.iter().filter(|p| SHELL_NAME.is_match(&p.name) && !is_claude(p) && SNAPSHOT.is_match(&p.command)).collect()
}

/// Every process below `pid`, depth first, never entering a claude process.
pub fn descendants_of(table: &[Proc], pid: u32) -> Vec<&Proc> {
    let mut children: HashMap<u32, Vec<&Proc>> = HashMap::new();
    for process in table {
        children.entry(process.ppid).or_default().push(process);
    }
    let mut found = Vec::new();
    let mut seen: HashSet<*const Proc> = HashSet::new();
    let mut waiting: Vec<&Proc> = children.get(&pid).map(|c| c.iter().rev().copied().collect()).unwrap_or_default();
    while let Some(child) = waiting.pop() {
        if is_claude(child) || !seen.insert(child) {
            continue;
        }
        found.push(child);
        if let Some(next) = children.get(&child.pid) {
            waiting.extend(next.iter().rev().copied());
        }
    }
    found
}

pub(crate) fn by_pid(table: &[Proc]) -> HashMap<u32, &Proc> {
    table.iter().map(|p| (p.pid, p)).collect()
}

pub fn has_claude_ancestor(table: &[Proc], pid: u32) -> bool {
    let known = by_pid(table);
    let parent = |p: &Proc| known.get(&p.ppid).copied();
    let mut current = known.get(&pid).and_then(|p| parent(p));
    let mut seen = HashSet::new();
    while let Some(process) = current.filter(|p| !seen.contains(&p.pid)) {
        if is_claude(process) {
            return true;
        }
        seen.insert(process.pid);
        current = parent(process);
    }
    false
}

/// Ends the tree leaf first through `kill` and gives the pids it ended; claude and `self_pid` are spared.
pub fn kill_tree(table: &[Proc], pid: u32, self_pid: u32, kill: &mut dyn FnMut(u32) -> Result<(), String>) -> Vec<u32> {
    let Some(root) = table.iter().find(|p| p.pid == pid) else { return Vec::new() };
    if is_claude(root) || pid == self_pid {
        return Vec::new();
    }
    let below = descendants_of(table, pid).into_iter().filter(|p| p.pid != self_pid).rev();
    let mut ended = Vec::new();
    for process in below.chain(std::iter::once(root)) {
        // A failure means it is already gone.
        if kill(process.pid).is_ok() {
            ended.push(process.pid);
        }
    }
    ended
}

/// `taskkill /T /F` on Windows, SIGKILL elsewhere. Starts one program.
pub fn system_kill(pid: u32, cwd: &str, env: &Env) -> Result<(), String> {
    // 0 and 1 name a process group or init, never a tool's child.
    if pid <= 1 {
        return Err(format!("refusing to end pid {pid}"));
    }
    let id = pid.to_string();
    // The JavaScript waits as long as it takes and its hook's own limit ends it; nothing ends a resident check, so this does.
    let ran = if env.is_windows() {
        output_of("taskkill", &["/T", "/F", "/PID", &id], cwd, env, TOOL_LIMIT_MS)
    } else {
        output_of("kill", &["-9", &id], cwd, env, TOOL_LIMIT_MS)
    };
    ran.map(|_| ()).map_err(|why| format!("pid {pid} was not ended: {why}"))
}

#[cfg(test)]
mod tests;
