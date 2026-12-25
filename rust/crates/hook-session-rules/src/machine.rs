//! The live machine behind `process_tree`: its processes, who started them, and the ending of one. The process table
//! comes through system calls. Git Bash hides from Windows which process started which and with what environment, so on
//! Windows [`shell_links`] starts one `sh` that reads them from its `/proc`.

use kit_base::Env;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::process_tree::{stem, Proc};

const MS_PER_S: f64 = 1000.0;
/// Set by Claude Code for every command it runs: the pid of that Claude.
const CLAUDE_PID: &str = "CLAUDE_PID=";

/// What a shell knows of a process it started. Pids are the system's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Link {
    pub pid: u32,
    /// 0 when the shell that started it is gone, or was none.
    pub parent: u32,
    /// Shared by everything one shell call started, also after that shell ended.
    pub session: u32,
    /// The Claude whose command started it, 0 when none did.
    pub claude: u32,
}

fn refreshed(which: ProcessesToUpdate, what: ProcessRefreshKind) -> System {
    let mut system = System::new();
    system.refresh_processes_specifics(which, true, what);
    system
}

/// Arguments as one line, one that is empty or holds a space in quotes.
fn command_line<'a>(args: impl Iterator<Item = std::borrow::Cow<'a, str>>) -> String {
    let quoted = |arg: std::borrow::Cow<str>| if arg.is_empty() || arg.contains(char::is_whitespace) { format!("\"{arg}\"") } else { arg.into_owned() };
    args.map(quoted).collect::<Vec<_>>().join(" ")
}

/// Every process. `Err` when the listing lacks this one, so cannot be whole.
pub fn table() -> Result<Vec<Proc>, String> {
    let system = refreshed(ProcessesToUpdate::All, ProcessRefreshKind::nothing().with_cpu().with_cmd(UpdateKind::Always));
    let rows: Vec<Proc> = system
        .processes()
        .iter()
        // A thread shares its process's fate.
        .filter(|(_, p)| p.thread_kind().is_none())
        .map(|(pid, p)| Proc {
            pid: pid.as_u32(),
            ppid: p.parent().map_or(0, Pid::as_u32),
            name: p.name().to_string_lossy().into_owned(),
            started_ms: p.start_time() as f64 * MS_PER_S,
            cpu_ms: p.accumulated_cpu_time() as f64,
            command: command_line(p.cmd().iter().map(|a| a.to_string_lossy())),
        })
        .collect();
    if rows.iter().any(|p| p.pid == std::process::id()) { Ok(rows) } else { Err("the process table is incomplete: it lacks this process".to_string()) }
}

fn claude_in<'a>(environment: impl Iterator<Item = std::borrow::Cow<'a, str>>) -> u32 {
    environment.filter_map(|entry| entry.strip_prefix(CLAUDE_PID)?.trim().parse().ok()).last().unwrap_or(0)
}

/// The Claude a process's own environment names, 0 when it names none or cannot be read.
pub fn claude_of(pid: u32) -> u32 {
    let pid = Pid::from_u32(pid);
    let system = refreshed(ProcessesToUpdate::Some(&[pid]), ProcessRefreshKind::nothing().with_environ(UpdateKind::Always));
    system.process(pid).map_or(0, |p| claude_in(p.environ().iter().map(|e| e.to_string_lossy())))
}

/// One line per Git Bash process (its pid, parent, session, Windows pid and Claude), then `end`. A process that goes
/// while it is read is left out.
#[cfg(windows)]
const LIST_LINKS: &str = r#"for d in /proc/[0-9]*; do
  { read -r ppid <"$d/ppid" && read -r sid <"$d/sid" && read -r win <"$d/winpid"; } 2>/dev/null || continue
  claude=0 vars=()
  { mapfile -t -d '' vars <"$d/environ"; } 2>/dev/null
  for v in "${vars[@]}"; do case $v in CLAUDE_PID=*) claude=${v#*=} ;; esac; done
  echo "${d#/proc/} $ppid $sid $win $claude"
done
echo end"#;

/// The rows of `LIST_LINKS`. A listing cut off, or a row that does not read, voids it all.
pub fn read_links(listing: &str) -> Result<Vec<Link>, String> {
    let mut rows: Vec<[u32; 5]> = Vec::new();
    let mut lines = listing.lines().map(str::trim_end);
    for line in lines.by_ref().take_while(|line| *line != "end") {
        let numbers: Vec<u32> = line.split(' ').map_while(|word| word.parse().ok()).collect();
        rows.push(<[u32; 5]>::try_from(numbers).map_err(|_| format!("the shell listing holds a row that does not read: {line:?}"))?);
    }
    if !listing.trim_end().ends_with("\nend") || lines.next().is_some() {
        return Err("the shell listing was cut off".to_string());
    }
    let system_pid = |pid: u32| rows.iter().find(|row| row[0] == pid).map(|row| row[3]);
    // Shell pid 1 stands for no parent; a parent that went while the listing ran is no parent any more.
    Ok(rows.iter().map(|&[_, parent, session, pid, claude]| Link { pid, parent: system_pid(parent).unwrap_or(0), session, claude }).collect())
}

#[cfg(windows)]
pub fn shell_links(cwd: &str, env: &Env) -> Result<Vec<Link>, String> {
    const LIMIT_MS: u64 = 60_000;
    read_links(&crate::process_tree::output_of("sh", &["-c", LIST_LINKS], cwd, env, LIMIT_MS)?)
}

#[cfg(not(windows))]
pub fn shell_links(_cwd: &str, _env: &Env) -> Result<Vec<Link>, String> {
    let system = refreshed(ProcessesToUpdate::All, ProcessRefreshKind::nothing().with_environ(UpdateKind::Always));
    let link = |(pid, p): (&Pid, &sysinfo::Process)| Link {
        pid: pid.as_u32(),
        // An orphan is given to pid 1.
        parent: p.parent().map(Pid::as_u32).filter(|above| *above > 1).unwrap_or(0),
        session: p.session_id().map_or(0, Pid::as_u32),
        claude: claude_in(p.environ().iter().map(|e| e.to_string_lossy())),
    };
    Ok(system.processes().iter().filter(|(_, p)| p.thread_kind().is_none()).map(link).collect())
}

/// `table` with the parents the shells know in place of the ones Windows lost.
pub fn with_links(table: &[Proc], links: &[Link]) -> Vec<Proc> {
    let parent = |p: &Proc| links.iter().find(|l| l.pid == p.pid && l.parent != 0).map_or(p.ppid, |l| l.parent);
    table.iter().map(|p| Proc { ppid: parent(p), ..p.clone() }).collect()
}

/// When the process that has `pid` now started, 0 when the system hides it; `None` when there is none.
pub fn started_of(pid: u32) -> Option<f64> {
    let pid = Pid::from_u32(pid);
    refreshed(ProcessesToUpdate::Some(&[pid]), ProcessRefreshKind::nothing()).process(pid).map(|p| p.start_time() as f64 * MS_PER_S)
}

/// Ends the one process `recorded` describes, not what is below it. Its start time and name are read again first, and
/// the process is held open from that read to the end, so its pid cannot pass to another. False when it had gone.
pub fn end(recorded: &Proc) -> Result<bool, String> {
    if recorded.pid <= 1 || recorded.pid == std::process::id() {
        return Err("it is never ended".to_string());
    }
    let pid = Pid::from_u32(recorded.pid);
    let system = refreshed(ProcessesToUpdate::Some(&[pid]), ProcessRefreshKind::nothing());
    let Some(live) = system.process(pid) else { return Ok(false) };
    if live.start_time() == 0 || live.start_time() as f64 * MS_PER_S != recorded.started_ms || stem(&live.name().to_string_lossy()) != stem(&recorded.name) {
        return Err("its pid belongs to another process by now".to_string());
    }
    if live.kill() { Ok(true) } else { Err("the system refused to end it".to_string()) }
}

#[cfg(test)]
mod tests;
