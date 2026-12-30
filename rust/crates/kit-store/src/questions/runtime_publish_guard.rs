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

/// What may follow a folder on a command line that names it: a separator, a quote, white space or the end. The curly quotes
/// count because PowerShell reads them as quotes.
const WIN_END: &str = r"(?=$|[\\/\s\x22\x27\u2018-\u201f])";
const POSIX_END: &str = r#"([/\[:space:]"']|‘|’|‚|‛|“|”|„|‟|$)"#;
const REGEX_SPECIAL: &str = r"\^$.|?*+(){[";

/// Constant text: the patterns and the caller's pid reach it through the environment.
const WIN_STOP: &str = r"$ps = @($env:KIT_STOP_PATTERNS -split '\n' | Where-Object { $_ }); $me = [int]$env:KIT_STOP_SELF; Get-CimInstance Win32_Process | Where-Object { $c = $_.CommandLine; $_.ProcessId -ne $me -and $_.ProcessId -ne $PID -and $c -and ($ps | Where-Object { [regex]::IsMatch($c, $_, 'IgnoreCase, CultureInvariant') }) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }";

/// One pattern per folder, matching whole path parts: .NET syntax on Windows, POSIX extended (pkill) elsewhere. A folder
/// that is empty once its trailing separators are gone matches nothing.
pub fn stop_patterns(dirs: &[String], windows: bool) -> Vec<String> {
    let end = if windows { WIN_END } else { POSIX_END };
    dirs.iter()
        .map(|dir| dir.trim_end_matches(['\\', '/']))
        .filter(|dir| !dir.is_empty())
        .map(|dir| {
            let literal: String = dir.chars().flat_map(|c| REGEX_SPECIAL.contains(c).then_some('\\').into_iter().chain([c])).collect();
            literal + end
        })
        .collect()
}

/// One process scan stops every process whose command line names one of the directories.
pub fn stop_processes_under(dirs: &[String], cwd: &str, env: &Env) {
    let patterns = stop_patterns(dirs, env.is_windows());
    if patterns.is_empty() {
        return;
    }
    if env.is_windows() {
        let mut child = env.clone();
        child.set("KIT_STOP_PATTERNS", &patterns.join("\n"));
        child.set("KIT_STOP_SELF", &std::process::id().to_string());
        exec::run("powershell", &["-NoProfile", "-Command", WIN_STOP], cwd, &child);
    } else {
        for pattern in &patterns {
            exec::run("pkill", &["-f", "--", pattern], cwd, env);
        }
    }
}

/// Removes the export at `path`, a folder in `parent`, trying again while something holds it; whether it is gone.
pub fn remove_scratch(parent: &str, path: &str) -> bool {
    for attempt in 0..=SCRATCH_RM_RETRIES {
        if fs::symlink_metadata(path).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound) {
            return true;
        }
        match kit_base::guarded_delete::remove_folder_beneath(parent.as_ref(), path.as_ref()) {
            Ok(()) => return true,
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
    dead.into_iter().zip(paths).filter(|(_, path)| remove_scratch(parent, path)).map(|(name, _)| name).collect()
}
