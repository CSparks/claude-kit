//! The reaper's per-user state under `<claude home>/claude-kit-state` (hooks/lib/reap-state.mjs): the throttle stamp and
//! the report a detached run leaves for the next SessionStart. `CLAUDE_KIT_REAP_STAMP_DIR` overrides the directory.

use std::fs;
use std::io;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};

use crate::js;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The state directory, created private when missing.
pub fn state_dir(env: &Env) -> io::Result<String> {
    let dir = match env.non_empty("CLAUDE_KIT_REAP_STAMP_DIR") {
        Some(named) => named.to_string(),
        None => {
            let claude = env.non_empty("CLAUDE_HOME").map_or_else(|| join(&[&env.home_dir(), ".claude"]), str::to_string);
            join(&[&claude, "claude-kit-state"])
        }
    };
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&dir)?;
    Ok(dir)
}

pub fn reap_stamp_path(env: &Env) -> io::Result<String> {
    Ok(join(&[&state_dir(env)?, "orphan-reaper.stamp"]))
}

fn report_path(env: &Env) -> io::Result<String> {
    Ok(join(&[&state_dir(env)?, "orphan-reaper.report"]))
}

/// The stamp's reading; a missing, unreadable or future-dated stamp reads as 0.
pub fn last_reap_ms(path: &str, now_ms: i64) -> f64 {
    let read = fs::read(path).map_or(0.0, |bytes| js::number(&String::from_utf8_lossy(&bytes)));
    let at = if read.is_nan() { 0.0 } else { read };
    if at > now_ms as f64 {
        0.0
    } else {
        at
    }
}

/// Keeps a detached run's lines for the next SessionStart.
pub fn write_report(lines: &[String], env: &Env) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    fs::write(report_path(env)?, format!("{}\n", lines.join("\n")))
}

/// The kept lines, once: the report is removed.
pub fn take_report(env: &Env) -> Vec<String> {
    let take = || -> io::Result<String> {
        let path = report_path(env)?;
        let bytes = fs::read(&path)?;
        match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        }
    };
    match take() {
        Ok(text) => text.trim_end_matches(jstext::is_space).split('\n').map(str::to_string).collect(),
        Err(_) => Vec::new(),
    }
}
