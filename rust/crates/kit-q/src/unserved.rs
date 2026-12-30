//! A Claude Code session in which no kit hook runs is told so by the commands it still runs (hooks/lib/unserved-session.mjs).
//! The hook service marks each session before each of its shell calls, so a command of a session that runs hooks finds a mark
//! younger than any call can last. No mark, or an old one, is a session that never loaded the module or lost it.

use std::fs;
use std::time::Duration;

use kit_base::Env;

use crate::ctx::{exists, join};

const SERVED_DIR: &str = "claude-kit-served";
/// Written once the service on this machine marks sessions at all.
const WATCH_STAMP: &str = "watch-since";
/// Above the longest foreground shell call of Claude Code, ten minutes.
const MARK_HOLDS: Duration = Duration::from_secs(15 * 60);
const TOLD_AGAIN: Duration = Duration::from_secs(24 * 60 * 60);
const NOTICE: &str = "KIT GATES OFF in this session: the hook service does not hear from it, so no kit hook runs here: no call, commit, questionnaire or reply is checked, and no ruling is put before you. \
Tell the maintainer in your next reply, before anything else: exit this session and run `claude --resume`. Until then hold every standing rule by hand, start no agent that writes files, \
and if you are such an agent, change nothing and report this to the agent that started you; the one agent that repairs the kit in its own folder goes on (KIT-D247). This is said once a day.";
/// What `q gates agent` answers in such a session, in place of the forms a dispatch needs.
pub const NO_WRITERS: &str = "q gates agent: REFUSED. KIT GATES OFF in this session: no hook checks what an agent started here does, so no agent that writes files may be started from it. \
Tell the maintainer: exit this session and run `claude --resume`, then start the writer. Until then start only agents that write nothing (claude-kit:analyst, claude-kit:researcher, claude-kit:code-reviewer).";

struct Session {
    dir: String,
    id: String,
}

/// How long ago `file` was written; one of the future counts as written now.
fn age(file: &str) -> Option<Duration> {
    fs::metadata(file).and_then(|meta| meta.modified()).ok().map(|at| at.elapsed().unwrap_or_default())
}

/// This session when no hook runs in it; `None` outside Claude Code and where the service has marked nothing yet.
fn unheard(env: &Env) -> Option<Session> {
    let id = env.non_empty("CLAUDE_CODE_SESSION_ID").filter(|id| id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))?;
    let home = env.non_empty("CLAUDE_HOME").map_or_else(|| join(&[&env.home_dir(), ".claude"]), str::to_string);
    let dir = join(&[&home, SERVED_DIR]);
    let is_heard = age(&join(&[&dir, id])).is_some_and(|age| age < MARK_HOLDS);
    let is_unheard = !is_heard && exists(&join(&[&dir, WATCH_STAMP]));
    is_unheard.then(|| Session { dir, id: id.to_string() })
}

/// Whether no hook runs in this session.
pub fn is_unserved(env: &Env) -> bool {
    unheard(env).is_some()
}

/// The notice for this session, `None` when hooks run in it or it was told today.
pub fn notice(env: &Env) -> Option<&'static str> {
    let Session { dir, id } = unheard(env)?;
    let told = join(&[&dir, &format!("told-{id}")]);
    if age(&told).is_some_and(|age| age < TOLD_AGAIN) {
        return None;
    }
    fs::write(&told, "").ok().map(|()| NOTICE)
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::time::SystemTime;

    use super::*;

    #[test]
    fn a_session_whose_mark_grew_old_is_told_once() {
        let home = join(&[&std::env::temp_dir().to_string_lossy(), &format!("kit-q-unserved-{}", std::process::id())]);
        let served = join(&[&home, SERVED_DIR]);
        fs::create_dir_all(&served).unwrap();
        let mut env = Env::from_process();
        for (name, value) in [("CLAUDE_HOME", home.as_str()), ("CLAUDE_CODE_SESSION_ID", "s1")] {
            env.set(name, value);
        }
        let mark = |ago: Duration| File::create(join(&[&served, "s1"])).unwrap().set_modified(SystemTime::now() - ago).unwrap();
        fs::write(join(&[&served, WATCH_STAMP]), "1").unwrap();
        mark(Duration::from_secs(11 * 60));
        assert!(!is_unserved(&env), "a call may last that long");
        mark(MARK_HOLDS + Duration::from_secs(1));
        assert!(is_unserved(&env));
        assert_eq!(notice(&env), Some(NOTICE));
        assert_eq!(notice(&env), None, "once");
        mark(Duration::ZERO);
        assert!(!is_unserved(&env), "the next event clears it");
        fs::remove_dir_all(home).unwrap();
    }
}
