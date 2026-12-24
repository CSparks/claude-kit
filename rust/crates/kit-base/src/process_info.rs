//! What a live process is: its command line and parent.

use crate::env::Env;
use crate::exec::run_status;
use crate::jstext;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessInfo {
    pub command: String,
    pub parent_pid: Option<u32>,
}

fn windows_info(out: &str) -> Option<ProcessInfo> {
    let mut lines = out.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line));
    let parent = lines.next()?;
    let command = jstext::trim(&lines.collect::<Vec<_>>().join(" ")).to_string();
    (!command.is_empty()).then(|| ProcessInfo { command, parent_pid: jstext::trim(parent).parse().ok().filter(|&p| p != 0) })
}

fn posix_info(out: &str) -> Option<ProcessInfo> {
    let digits = out.len() - out.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = &out[digits..];
    let command = rest.trim_start_matches(jstext::is_space);
    if digits == 0 || command.len() == rest.len() || command.is_empty() || command.contains('\n') {
        return None;
    }
    Some(ProcessInfo { command: command.to_string(), parent_pid: out[..digits].parse().ok() })
}

/// `None` when the scan finds nothing or cannot run. `cwd` is where the scanner starts.
pub fn process_info(pid: u32, cwd: &str, env: &Env) -> Option<ProcessInfo> {
    let found = if env.is_windows() {
        let script = format!(
            "$p = Get-CimInstance Win32_Process -Filter 'ProcessId={pid}'; if ($p) {{ $p.ParentProcessId; $p.CommandLine }}"
        );
        run_status("powershell", &["-NoProfile", "-Command", &script], cwd, env)
    } else {
        run_status("ps", &["-o", "ppid=", "-o", "args=", "-p", &pid.to_string()], cwd, env)
    };
    let out = jstext::trim(&found.out);
    if found.code != 0 || out.is_empty() {
        return None;
    }
    if env.is_windows() { windows_info(out) } else { posix_info(out) }
}
