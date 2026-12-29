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
Tell the maintainer in your next reply, before anything else: exit this session and run `claude --resume`. Until then hold every standing rule by hand, start no agent that writes files, \
and if you are such an agent, change nothing and report this to the agent that started you.";
/// What `q gates agent` answers in such a session, in place of the forms a dispatch needs.
pub const NO_WRITERS: &str = "q gates agent: REFUSED. KIT GATES OFF in this session: no hook checks what an agent started here does, so no agent that writes files may be started from it. \
Tell the maintainer: exit this session and run `claude --resume`, then start the writer. Until then start only agents that write nothing (claude-kit:analyst, claude-kit:researcher, claude-kit:code-reviewer).";

struct Session {
    dir: String,
    id: String,
}

/// This session when no hook runs in it; `None` outside Claude Code and where the service has marked nothing yet.
fn unheard(env: &Env) -> Option<Session> {
    let id = env.non_empty("CLAUDE_CODE_SESSION_ID").filter(|id| id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))?;
    let home = env.non_empty("CLAUDE_HOME").map_or_else(|| join(&[&env.home_dir(), ".claude"]), str::to_string);
    let dir = join(&[&home, SERVED_DIR]);
    let is_unheard = exists(&join(&[&dir, WATCH_STAMP])) && !exists(&join(&[&dir, id]));
    is_unheard.then(|| Session { dir, id: id.to_string() })
}

/// Whether no hook runs in this session.
pub fn is_unserved(env: &Env) -> bool {
    unheard(env).is_some()
}

/// The notice for this session, `None` when hooks run in it or it was told a short while ago.
pub fn notice(env: &Env) -> Option<&'static str> {
    let Session { dir, id } = unheard(env)?;
    let told = join(&[&dir, &format!("told-{id}")]);
    let age = fs::metadata(&told).and_then(|meta| meta.modified()).ok().map(|at| at.elapsed().unwrap_or_default());
    if age.is_some_and(|age| age < TOLD_AGAIN) {
        return None;
    }
    fs::write(&told, "").ok().map(|()| NOTICE)
}
