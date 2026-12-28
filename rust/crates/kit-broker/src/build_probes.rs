//! The machine facts the build budget reads while a build waits (scripts/broker/build-probes.mjs): free commit memory and
//! whether a game runs. On Windows both are system calls, so a waiting build starts no program.

use kit_base::process_table::Row;
use kit_base::runner::{run_program, Program};
use kit_base::Env;
use regex::RegexBuilder;

pub const PROBE_TIMEOUT_MS: u64 = 15000;
/// Between a built program's own name and the tag of the copy the runner starts.
pub const COPY_MARK: &str = ".kitrun-";

/// The stdout of `cmd`, `None` when it cannot start, fails or runs past `timeout_ms` (it is then killed).
pub fn probe_output(cmd: &str, args: &[&str], timeout_ms: u64, env: &Env) -> Option<String> {
    let ran = run_program(&Program { program: cmd, args, cwd: ".", env, stdin: None, limit_ms: Some(timeout_ms) });
    ran.succeeded().then(|| String::from_utf8_lossy(&ran.stdout).into_owned())
}

#[cfg(windows)]
fn read_commit_free() -> Option<f64> {
    use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
    let bytes = u32::try_from(size_of::<PERFORMANCE_INFORMATION>()).ok()?;
    // SAFETY: the struct is plain numbers, and `bytes` is its size.
    let read = unsafe {
        let mut info: PERFORMANCE_INFORMATION = std::mem::zeroed();
        info.cb = bytes;
        (GetPerformanceInfo(&mut info, bytes) != 0).then_some(info)
    }?;
    Some(read.CommitLimit.saturating_sub(read.CommitTotal) as f64 * read.PageSize as f64)
}

#[cfg(not(windows))]
fn read_commit_free() -> Option<f64> {
    const KIB: f64 = 1024.0;
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kib = |key: &str| info.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix(':')?.split_whitespace().next()?.parse::<f64>().ok());
    Some((kib("CommitLimit")? - kib("Committed_AS")?) * KIB)
}

/// Free commit memory in bytes, `None` where the system gives none; `CLAUDE_KIT_COMMIT_FREE_BYTES` overrides.
pub fn commit_free_bytes(env: &Env) -> Option<f64> {
    match env.non_empty("CLAUDE_KIT_COMMIT_FREE_BYTES") {
        Some(forced) => forced.parse().ok(),
        None => read_commit_free(),
    }
}

/// An image name without `.exe` and the tag of a copy: `probe.kitrun-7-x.exe` is `probe`.
pub fn built_name(image: &str) -> &str {
    let stem = if image.to_ascii_lowercase().ends_with(".exe") { &image[..image.len() - ".exe".len()] } else { image };
    stem.split(COPY_MARK).next().unwrap_or(stem)
}

/// Whether a program whose name matches one of `patterns` runs; `CLAUDE_KIT_GAME_RUNNING` overrides.
pub fn game_running(patterns: &[String], rows: &[Row], env: &Env) -> bool {
    if let Some(forced) = env.non_empty("CLAUDE_KIT_GAME_RUNNING") {
        return forced == "1";
    }
    let games: Vec<_> = patterns.iter().filter_map(|p| RegexBuilder::new(p).case_insensitive(true).build().ok()).collect();
    rows.iter().any(|row| games.iter().any(|game| game.is_match(built_name(&row.name))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_probe_returns_stdout_or_nothing() {
        let env = Env::from_process();
        let out = probe_output("git", &["--version"], PROBE_TIMEOUT_MS, &env);
        assert!(out.is_some_and(|text| text.starts_with("git version")));
        assert_eq!(probe_output("git", &["no-such-command"], PROBE_TIMEOUT_MS, &env), None);
        assert_eq!(probe_output("no-such-program-kit", &[], PROBE_TIMEOUT_MS, &env), None);
    }

    #[test]
    fn a_game_is_known_by_its_name_a_copy_of_it_included() {
        let row = |name: &str| [Row { pid: 1, parent: 0, name: name.to_string() }];
        let patterns = ["^dirt-empire$".to_string(), "(".to_string()];
        let env = Env::default();
        assert!(game_running(&patterns, &row("Dirt-Empire.exe"), &env) && game_running(&patterns, &row("dirt-empire.kitrun-7-x.exe"), &env));
        assert!(!game_running(&patterns, &row("dirt-empire-tool.exe"), &env));
        assert!(game_running(&patterns, &[], &Env::from_pairs([("CLAUDE_KIT_GAME_RUNNING", "1")])));
    }

    /// Windows' own report of the same number, read by a program: both move while other programs run.
    #[cfg(windows)]
    #[test]
    fn the_free_commit_memory_is_what_windows_reports() {
        const SLACK_BYTES: f64 = (4u64 << 30) as f64;
        let env = Env::default();
        let query = "(Get-CimInstance Win32_OperatingSystem).FreeVirtualMemory";
        let reported = kit_base::exec::run("powershell", &["-NoProfile", "-Command", query], ".", &Env::from_process());
        let reported = reported.trim().parse::<f64>().expect("a number") * 1024.0;
        let read = commit_free_bytes(&env).expect("a reading");
        assert!((read - reported).abs() < SLACK_BYTES, "{read} against {reported}");
    }
}
