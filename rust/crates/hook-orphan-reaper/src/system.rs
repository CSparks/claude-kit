//! The system's process table, read through system calls, and the ending of one process. On Windows `sysinfo` ends it
//! by starting `taskkill /PID <pid> /F`, that one process and not its tree.

use hook_session_rules::process_tree::Proc;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const MS_PER_S: f64 = 1000.0;

fn refreshed(which: ProcessesToUpdate) -> System {
    let mut system = System::new();
    system.refresh_processes_specifics(which, true, ProcessRefreshKind::nothing().with_cpu().with_cmd(UpdateKind::Always));
    system
}

pub fn table() -> Vec<Proc> {
    refreshed(ProcessesToUpdate::All)
        .processes()
        .iter()
        .map(|(pid, p)| Proc {
            pid: pid.as_u32(),
            ppid: p.parent().map_or(0, Pid::as_u32),
            name: p.name().to_string_lossy().into_owned(),
            started_ms: p.start_time() as f64 * MS_PER_S,
            cpu_ms: p.accumulated_cpu_time() as f64,
            command: p.cmd().iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" "),
        })
        .collect()
}

/// Ends the process `recorded` describes. False, ending nothing, when its pid now belongs to a process with another
/// start time, or is this process or init.
pub fn end(recorded: &Proc) -> bool {
    if recorded.pid <= 1 || recorded.pid == std::process::id() {
        return false;
    }
    let pid = Pid::from_u32(recorded.pid);
    let system = refreshed(ProcessesToUpdate::Some(&[pid]));
    system.process(pid).is_some_and(|p| p.start_time() as f64 * MS_PER_S == recorded.started_ms && p.kill())
}
