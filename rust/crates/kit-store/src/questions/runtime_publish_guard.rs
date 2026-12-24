//! The part of scripts/runtime-publish-guard.mjs a hook reaches: removing the verify copies of dead publishes. The publish
//! lock and its git calls stay JavaScript.

use std::fs;
use std::thread;
use std::time::Duration;

use kit_base::jspath::{self, Style};
use kit_base::{exec, Env};

use crate::js::pattern;

const SCRATCH_RM_RETRIES: u64 = 10;
const SCRATCH_RM_DELAY_MS: u64 = 300;

fn ps_quoted(dir: &str) -> String {
    format!("'{}'", dir.replace('\'', "''"))
}

fn win_stop(dirs: &[String], own_pid: u32) -> String {
    let list = dirs.iter().map(|d| ps_quoted(d)).collect::<Vec<_>>().join(", ");
    format!("$ds = @({list}); Get-CimInstance Win32_Process | Where-Object {{ $c = $_.CommandLine; $_.ProcessId -ne {own_pid} -and $_.ProcessId -ne $PID -and $c -and ($ds | Where-Object {{ $c.IndexOf($_, [StringComparison]::OrdinalIgnoreCase) -ge 0 }}) }} | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }}")
}

/// One process scan stops every process whose command line names one of the directories.
pub fn stop_processes_under(dirs: &[String], cwd: &str, env: &Env) {
    if env.is_windows() {
        exec::run("powershell", &["-NoProfile", "-Command", &win_stop(dirs, std::process::id())], cwd, env);
    } else {
        for dir in dirs {
            exec::run("pkill", &["-f", dir], cwd, env);
        }
    }
}

fn remove_tree(path: &str) -> bool {
    for attempt in 0..=SCRATCH_RM_RETRIES {
        match fs::remove_dir_all(path) {
            Ok(()) => return true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return true,
            // A file of the same name is removed as `rmSync` removes it.
            Err(_) if fs::remove_file(path).is_ok() => return true,
            Err(_) if attempt < SCRATCH_RM_RETRIES => thread::sleep(Duration::from_millis(SCRATCH_RM_DELAY_MS * (attempt + 1))),
            Err(_) => {}
        }
    }
    false
}

/// Removes the `.kit-verify-<sha>-<pid>` copies in `parent` whose publish is dead and returns their names. `stop` ends the
/// processes holding them (`stop_processes_under`); a copy still held is swept on the next run.
pub fn sweep_scratch(parent: &str, is_alive: &dyn Fn(u64) -> bool, stop: &dyn Fn(&[String])) -> Vec<String> {
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let scratch = pattern!(r"^\.kit-verify-[0-9a-f]+-(\d+)$");
    let mut dead: Vec<String> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| scratch.captures(name).is_some_and(|m| !is_alive(m[1].parse().unwrap_or(u64::MAX))))
        .collect();
    if dead.is_empty() {
        return dead;
    }
    dead.sort();
    let paths: Vec<String> = dead.iter().map(|name| jspath::join(Style::native(), &[parent, name])).collect();
    stop(&paths);
    dead.into_iter().zip(paths).filter(|(_, path)| remove_tree(path)).map(|(name, _)| name).collect()
}
