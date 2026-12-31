//! Proof that a hook ran in a session (hooks/lib/gate-heartbeat.mjs): one empty file per session, event and script, and one
//! per tool seen. The wiring check reads them to name a gate the session never ran.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::turn_state;

use crate::payload::{Event, Payload};

const FOLDER: &str = "gate-heartbeats";
const NAME_MAX: usize = 80;

/// The user's id as the JavaScript names the state folder after it; `None` on Windows.
fn uid(env: &Env) -> Option<u32> {
    #[cfg(unix)]
    return fs::metadata(env.home_dir()).ok().map(|home| std::os::unix::fs::MetadataExt::uid(&home));
    #[cfg(not(unix))]
    {
        let _ = env;
        None
    }
}

/// A name as a file name: each unsafe UTF-16 unit is `_`, 80 at most.
pub fn safe(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            let kept = c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
            std::iter::repeat_n(if kept { c } else { '_' }, if kept { 1 } else { c.len_utf16() })
        })
        .take(NAME_MAX)
        .collect()
}

/// The folder of a session's markers.
pub fn session_dir(env: &Env, session: &str) -> String {
    jspath::join(Style::native(), &[&turn_state::state_dir(env, uid(env)), FOLDER, &safe(session)])
}

/// Marks that the hooks of an event ran, and the tool of a tool event. One listing tells which markers are there: a test of
/// each file is slow, and they stand in line for each other. Best effort: a marker never breaks a hook.
pub fn record<'a>(env: &Env, payload: &Payload, hooks: impl Iterator<Item = &'a str>) {
    let (session, event, tool) = (payload.session_id(), payload.event(), payload.tool_name());
    if session.is_empty() {
        return;
    }
    let mut due: Vec<String> = hooks.map(|hook| format!("run.{}.{}", event.name(), safe(&format!("{hook}.mjs")))).collect();
    if due.is_empty() {
        return;
    }
    if matches!(event, Event::PreToolUse | Event::PostToolUse) && !tool.is_empty() {
        due.push(format!("tool.{}", safe(tool)));
    }
    let dir = session_dir(env, session);
    let there: HashSet<OsString> = fs::read_dir(&dir).map(|listing| listing.flatten().map(|entry| entry.file_name()).collect()).unwrap_or_default();
    due.retain(|name| !there.contains(OsStr::new(name)));
    if !due.is_empty() && fs::create_dir_all(&dir).is_ok() {
        for name in due {
            let _ = fs::write(jspath::join(Style::native(), &[&dir, &name]), "");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use serde_json::json;

    #[test]
    fn a_run_and_its_tool_leave_one_marker_each() {
        let dir = TempDir::new("beat");
        let env = Env::from_pairs([("CLAUDE_KIT_TURN_STATE", dir.path("state").as_str())]);
        let event = |session: &str| {
            Payload::from_value(json!({ "hook_event_name": "PreToolUse", "session_id": session, "tool_name": "mcp__a/b" })).unwrap()
        };
        let mark = |session: &str, hooks: &[&str]| record(&env, &event(session), hooks.iter().copied());
        mark("s:1", &["workflow-gate"]);
        mark("s:1", &["workflow-gate", "resume-check"]);
        mark("", &["workflow-gate"]);
        mark("s:2", &[]);
        let mut names: Vec<String> =
            fs::read_dir(dir.path("state/gate-heartbeats/s_1")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["run.PreToolUse.resume-check.mjs", "run.PreToolUse.workflow-gate.mjs", "tool.mcp__a_b"]);
        assert_eq!(fs::read_dir(dir.path("state/gate-heartbeats")).unwrap().count(), 1);
    }
}
