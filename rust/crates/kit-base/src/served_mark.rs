//! The marks by which the hook service says which Claude Code sessions it hears from: one empty file per session, its time
//! renewed at the session's events (hook-riders `gates_off_notice` writes them). A session with no mark, or an old one, is one
//! in which no hook runs, once it has made a call.

use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::jspath::{self, Style};
use crate::Env;

/// Under Claude's home, which every session of the user shares, whatever its temp folder.
const DIR: &str = "claude-kit-served";
/// Written once the service on this machine marks sessions at all.
pub const WATCH_STAMP: &str = "watch-since";
/// Above the longest foreground shell call of Claude Code, ten minutes.
pub const HOLDS: Duration = Duration::from_secs(15 * 60);

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// Claude Code's folder of the user.
pub fn claude_home(env: &Env) -> String {
    env.non_empty("CLAUDE_HOME").map_or_else(|| join(&[&env.home_dir(), ".claude"]), str::to_string)
}

pub fn dir(env: &Env) -> String {
    join(&[&claude_home(env), DIR])
}

/// A session id is a file name here, so one that is a path names no session.
pub fn is_id(session: &str) -> bool {
    !session.is_empty() && session.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// How long ago `file` was written; one of the future counts as written now.
pub fn age(file: &str) -> Option<Duration> {
    fs::metadata(file).and_then(|meta| meta.modified()).ok().map(|at| at.elapsed().unwrap_or_default())
}

/// Whether the service heard from `session` within [`HOLDS`]. True on a machine whose service has marked nothing yet.
pub fn is_heard(dir: &str, session: &str) -> bool {
    age(&join(&[dir, session])).is_some_and(|age| age < HOLDS) || !Path::new(&join(&[dir, WATCH_STAMP])).exists()
}
