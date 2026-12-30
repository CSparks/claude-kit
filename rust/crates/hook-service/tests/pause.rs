//! The pause of the checks as a session meets it, through the service's port.

mod common;

use common::Service;
use kit_base::iso_time::iso_string;
use kit_base::Clock;
use serde_json::{json, Value};

const ORDER: &str = "Pause the checks for 30 minutes";
/// A command the branch guard refuses.
const REFUSED: &str = "git checkout -b other";

struct Session {
    service: Service,
    transcript: String,
}

impl Session {
    fn new() -> Session {
        let service = Service::start(|_, _| Vec::new());
        let transcript = service.dir.write("s.jsonl", "");
        Session { service, transcript }
    }

    fn send(&self, mut payload: Value) -> Value {
        payload["session_id"] = json!("s1");
        payload["transcript_path"] = json!(self.transcript);
        self.service.send("repo", &payload).unwrap()
    }

    fn prompt(&self, text: &str, kind: &str) -> Value {
        let answer = self.send(json!({ "hook_event_name": "UserPromptSubmit", "prompt": text }));
        let row = json!({ "type": "user", "uuid": text, "timestamp": iso_string(Clock::system().now_ms), "entrypoint": "cli",
            "origin": { "kind": kind }, "promptSource": "typed", "message": { "role": "user", "content": text } });
        let before = std::fs::read_to_string(&self.transcript).unwrap();
        self.service.dir.write("s.jsonl", &format!("{before}{row}\n"));
        answer
    }

    fn status(&self) -> Value {
        self.send(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": REFUSED } }))["status"].clone()
    }

    fn stop(&self) -> Value {
        self.send(json!({ "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "Done." }))["status"].clone()
    }
}

#[test]
fn a_typed_order_lets_a_refused_command_pass_until_it_is_ended() {
    let session = Session::new();
    assert_eq!(session.status(), 2);
    session.prompt(ORDER, "peer");
    assert_eq!(session.status(), 2, "another agent's message");
    session.prompt(ORDER, "human");
    assert_eq!(session.status(), 0);
    assert_eq!(session.stop(), 0);
    let told = session.prompt("Go on", "human");
    assert!(told["stdout"].as_str().unwrap().contains("KIT CHECKS PAUSED until"), "{told}");
    let told = session.prompt("Resume the checks", "human");
    assert!(told["stdout"].as_str().unwrap().contains("ON again"), "{told}");
    assert_eq!(session.status(), 2);
    assert_eq!(session.stop(), 0, "the turn after a pause can end");
}
