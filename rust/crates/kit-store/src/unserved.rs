//! A Claude Code session in which no kit hook runs is told so by the commands it still runs (hooks/lib/unserved-session.mjs).
//! The hook service marks each session before each of its shell calls, so a command of a session that runs hooks finds a mark
//! younger than any call can last. No mark, or an old one, is a session that never loaded the module or lost it.

use std::fs;
use std::time::Duration;

use kit_base::jspath::{self, Style};
use kit_base::served_mark::{self, age, is_heard, is_id};
use kit_base::Env;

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

/// The caller's session when no hook runs in it; `None` outside Claude Code and where the service has marked nothing yet.
fn unheard(env: &Env) -> Option<Session> {
    let id = env.non_empty("CLAUDE_CODE_SESSION_ID").filter(|id| is_id(id))?;
    let dir = served_mark::dir(env);
    (!is_heard(&dir, id)).then(|| Session { dir, id: id.to_string() })
}

/// Whether the caller's session is one no hook runs in.
pub fn is_unserved(env: &Env) -> bool {
    unheard(env).is_some()
}

/// The notice for the caller's session, `None` when hooks run in it or it was told within a day.
pub fn notice(env: &Env) -> Option<&'static str> {
    let Session { dir, id } = unheard(env)?;
    let told = jspath::join(Style::native(), &[&dir, &format!("told-{id}")]);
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
        let home = std::env::temp_dir().join(format!("kit-unserved-{}", std::process::id()));
        let mut env = Env::from_process();
        for (name, value) in [("CLAUDE_HOME", home.to_string_lossy().as_ref()), ("CLAUDE_CODE_SESSION_ID", "s1")] {
            env.set(name, value);
        }
        let served = std::path::PathBuf::from(served_mark::dir(&env));
        fs::create_dir_all(&served).unwrap();
        let mark = |ago: Duration| File::create(served.join("s1")).unwrap().set_modified(SystemTime::now() - ago).unwrap();
        fs::write(served.join(served_mark::WATCH_STAMP), "1").unwrap();
        mark(Duration::from_secs(11 * 60));
        assert!(!is_unserved(&env), "a call may last that long");
        mark(served_mark::HOLDS + Duration::from_secs(1));
        assert!(is_unserved(&env));
        assert_eq!(notice(&env), Some(NOTICE));
        assert_eq!(notice(&env), None, "once");
        mark(Duration::ZERO);
        assert!(!is_unserved(&env), "the next event clears it");
        fs::remove_dir_all(home).unwrap();
    }
}
