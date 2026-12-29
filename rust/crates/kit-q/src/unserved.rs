//! A Claude Code session in which no kit hook runs is told so by the commands it still runs (hooks/lib/unserved-session.mjs).
//! The hook service leaves a mark for each session it hears from, before that session's first command can run.

use std::fs;
use std::time::Duration;

use kit_base::Env;

use crate::ctx::{exists, join};

const SERVED_DIR: &str = "claude-kit-served";
/// Written once the service on this machine marks sessions at all.
const WATCH_STAMP: &str = "watch-since";
const TOLD_AGAIN: Duration = Duration::from_secs(10 * 60);
const NOTICE: &str = "KIT GATES OFF in this session: the hook service has never heard from it, so no kit hook runs here: no call, commit, questionnaire or reply is checked, and no ruling is put before you. \
Tell the maintainer in your next reply, before anything else: exit this session and run `claude --resume`. Until then hold every standing rule by hand.";

/// The notice for this session, `None` when hooks run in it or it was told a short while ago.
pub fn notice(env: &Env) -> Option<&'static str> {
    let session = env.non_empty("CLAUDE_CODE_SESSION_ID").filter(|id| id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))?;
    let home = env.non_empty("CLAUDE_HOME").map_or_else(|| join(&[&env.home_dir(), ".claude"]), str::to_string);
    let dir = join(&[&home, SERVED_DIR]);
    if !exists(&join(&[&dir, WATCH_STAMP])) || exists(&join(&[&dir, session])) {
        return None;
    }
    let told = join(&[&dir, &format!("told-{session}")]);
    let age = fs::metadata(&told).and_then(|meta| meta.modified()).ok().map(|at| at.elapsed().unwrap_or_default());
    if age.is_some_and(|age| age < TOLD_AGAIN) {
        return None;
    }
    fs::write(&told, "").ok().map(|()| NOTICE)
}
