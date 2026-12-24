//! Proof that a hook ran in a session (hooks/lib/gate-heartbeat.mjs): one empty file per session, event and script, and one
//! per tool seen. The wiring check reads them to name a gate the session never ran.

use std::fs;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::turn_state;

use crate::payload::{Event, Payload};
use crate::riders::uid;

const FOLDER: &str = "gate-heartbeats";
const NAME_MAX: usize = 80;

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

fn touch(dir: &str, name: &str) {
    let file = jspath::join(Style::native(), &[dir, name]);
    if !Path::new(&file).exists() {
        let _ = fs::create_dir_all(dir).and_then(|()| fs::write(file, ""));
    }
}

/// Marks that `hook` ran, and the tool of a tool event. Best effort: a marker never breaks a hook.
pub fn record(env: &Env, payload: &Payload, hook: &str) {
    let (session, event, tool) = (payload.session_id(), payload.event(), payload.tool_name());
    if session.is_empty() {
        return;
    }
    let dir = session_dir(env, session);
    touch(&dir, &format!("run.{}.{}", event.name(), safe(&format!("{hook}.mjs"))));
    if matches!(event, Event::PreToolUse | Event::PostToolUse) && !tool.is_empty() {
        touch(&dir, &format!("tool.{}", safe(tool)));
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
        record(&env, &event("s:1"), "workflow-gate");
        record(&env, &event("s:1"), "workflow-gate");
        record(&env, &event(""), "workflow-gate");
        let mut names: Vec<String> =
            fs::read_dir(dir.path("state/gate-heartbeats/s_1")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["run.PreToolUse.workflow-gate.mjs", "tool.mcp__a_b"]);
        assert_eq!(fs::read_dir(dir.path("state/gate-heartbeats")).unwrap().count(), 1);
    }
}
