//! The permission mode of each session and agent. The module's payload of a tool call has none, as nothing tells it before the
//! call; the events around it do. So the service keeps the last one it heard and puts it on a call that lacks it.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use hook_core::Event;
use serde_json::Value;

const MODE: &str = "permission_mode";

/// The session's id and the agent's, "" for the main thread.
type Who = (String, String);

#[derive(Default)]
pub struct Modes(Mutex<HashMap<Who, String>>);

impl Modes {
    /// Keeps the mode `payload` names, or puts the one kept in it: the agent's own, else that of its session's main thread.
    /// Before a session's first event with a mode the payload stays without.
    pub fn settle(&self, payload: &mut Value) {
        let text = |field: &str| payload[field].as_str().unwrap_or("").to_string();
        let (session, agent, named) = (text("session_id"), text("agent_id"), text(MODE));
        if session.is_empty() {
            return;
        }
        let ends = !agent.is_empty() && payload["hook_event_name"] == Event::SubagentStop.name();
        let who = (session, agent);
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if ends {
            kept.remove(&who);
        } else if !named.is_empty() {
            kept.insert(who, named);
        } else if let Some(mode) = kept.get(&who).or_else(|| kept.get(&(who.0.clone(), String::new()))) {
            payload[MODE] = Value::from(mode.as_str());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_call_gets_the_last_mode_of_its_agent_or_of_its_session() {
        let modes = Modes::default();
        let hear = |event: &str, session: &str, agent: &str, mode: &str| {
            modes.settle(&mut json!({ "hook_event_name": event, "session_id": session, "agent_id": agent, MODE: mode }));
        };
        let mode = |session: &str, agent: &str| {
            let mut call = json!({ "hook_event_name": "PreToolUse", "session_id": session, "agent_id": agent });
            modes.settle(&mut call);
            call[MODE].as_str().unwrap_or("").to_string()
        };
        assert_eq!(mode("s", ""), "", "none was heard yet");
        hear("UserPromptSubmit", "s", "", "auto");
        assert_eq!([mode("s", ""), mode("s", "a"), mode("other", "")], ["auto", "auto", ""]);
        hear("PostToolUse", "s", "a", "default");
        assert_eq!([mode("s", ""), mode("s", "a"), mode("s", "b")], ["auto", "default", "auto"]);
        hear("SubagentStop", "s", "a", "default");
        hear("PostToolUse", "s", "", "plan");
        assert_eq!([mode("s", ""), mode("s", "a")], ["plan", "plan"]);
    }
}
