//! A message refused while its recipient's edits are out is kept and handed over by the kit (KIT-T2667).

use std::fs;

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::{wiring, Answer, Check, Event};
use hook_resume_check::{CHECK, KEPT};
use kit_base::iso_time::iso_string;
use serde_json::{json, Value};

const SECOND: i64 = 1000;

/// A session whose agent a1 has an edit on its way.
fn session() -> TempDir {
    let dir = TempDir::new("kept");
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    for folder in ["repo/.git/objects", "repo/.git/refs", "repo/.ai"] {
        fs::create_dir_all(dir.path(folder)).unwrap();
    }
    dir.write("repo/Cargo.toml", "[package]\nname = \"a\"\n");
    let edit = json!({ "type": "tool_use", "id": "e", "name": "Edit", "input": { "file_path": dir.path("repo/src/one.rs") } });
    written(&dir, &json!({ "timestamp": iso_string(TEST_NOW_MS - SECOND), "message": { "content": [edit] } }));
    dir
}

/// Adds a row to a1's transcript.
fn written(dir: &TempDir, row: &Value) {
    let rows = fs::read_to_string(dir.path("session/subagents/agent-a1.jsonl")).unwrap_or_default();
    dir.write("session/subagents/agent-a1.jsonl", &format!("{rows}{row}\n"));
}

fn run(dir: &TempDir, check: &dyn Check, after_ms: i64, fields: Value) -> Answer {
    let mut payload = json!({ "session_id": "S1", "transcript_path": dir.path("session.jsonl") });
    payload.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let call = TestCall::new(payload).cwd(&dir.path("repo")).env("CLAUDE_KIT_TURN_STATE", &dir.path("state")).env("CLAUDE_KIT_BUILD_SLOT_DIR", &dir.path("slots"));
    call.now_ms(TEST_NOW_MS + after_ms).run(check).expect("never a fault")
}

fn send(dir: &TempDir, message: Value) -> String {
    let fields = json!({ "hook_event_name": "PreToolUse", "tool_name": "SendMessage", "tool_input": { "to": "a1", "message": message } });
    run(dir, CHECK, 0, fields).refusal.unwrap_or_default()
}

/// What `agent` hears when a tool of its next round has answered.
fn round(dir: &TempDir, agent: &str, after_ms: i64) -> String {
    run(dir, KEPT, after_ms, json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "agent_id": agent })).context.unwrap_or_default()
}

fn hand_back(dir: &TempDir, event: &str, again: bool) -> String {
    let fields = json!({ "hook_event_name": event, "tool_name": "SubagentHandback", "agent_id": "a1", "stop_hook_active": again });
    run(dir, KEPT, 5 * SECOND, fields).refusal.unwrap_or_default()
}

#[test]
fn a_refused_message_comes_with_the_next_round_once() {
    let dir = session();
    let sent = send(&dir, json!("Use the other seed."));
    assert!(sent.contains("KEPT, NOT LOST") && sent.contains("Do not send it again") && !sent.contains("NOT SENT"), "{sent}");
    send(&dir, json!("Use the other seed."));
    send(&dir, json!("And stop at the gate."));
    assert_eq!(round(&dir, "a2", SECOND), "", "another agent's");
    assert_eq!(round(&dir, "", SECOND), "", "the main thread");
    let said = round(&dir, "a1", SECOND);
    assert_eq!((said.matches("Use the other seed.").count(), said.matches("And stop at the gate.").count()), (1, 1), "{said}");
    assert!(said.contains("the session that coordinates you"), "{said}");
    assert_eq!(round(&dir, "a1", SECOND), "", "the round's other answers");
    written(&dir, &json!({ "attachment": { "content": said } }));
    assert_eq!(round(&dir, "a1", 90 * SECOND), "", "it is read");
    assert_eq!(hand_back(&dir, "PreToolUse", false), "");
}

#[test]
fn a_message_that_never_reached_the_transcript_comes_again() {
    let dir = session();
    send(&dir, json!("Use the other seed."));
    assert!(!round(&dir, "a1", SECOND).is_empty());
    assert!(round(&dir, "a1", 90 * SECOND).contains("Use the other seed."));
}

#[test]
fn a_hand_back_waits_for_a_kept_message() {
    for event in ["PreToolUse", "SubagentStop"] {
        let dir = session();
        send(&dir, json!("Use the other seed."));
        let refused = hand_back(&dir, event, false);
        assert!(refused.contains("Use the other seed.") && refused.contains("hand back again"), "{event}: {refused}");
        written(&dir, &json!({ "message": { "content": refused } }));
        assert_eq!(hand_back(&dir, event, true), "", "{event}: it is read");
    }
}

#[test]
fn a_stop_is_refused_once_though_no_transcript_shows_it() {
    let dir = session();
    send(&dir, json!("Use the other seed."));
    assert!(!hand_back(&dir, "SubagentStop", false).is_empty());
    assert_eq!(hand_back(&dir, "SubagentStop", true), "");
}

/// A stop leaves the edit of an agent unanswered, and the message is what resumes it (KIT-T2537).
#[test]
fn a_message_to_an_agent_that_was_ended_goes_out() {
    let dir = session();
    let ended = |ago_ms: i64| {
        let notice = "<task-notification>\n<task-id>a1</task-id>\n<status>killed</status>\n</task-notification>";
        json!({ "type": "queue-operation", "operation": "enqueue", "timestamp": iso_string(TEST_NOW_MS - ago_ms), "content": notice })
    };
    dir.write("session.jsonl", &format!("{}\n", ended(5 * SECOND)));
    assert!(send(&dir, json!("Go on.")).contains("KEPT"), "it was resumed since and edits again");
    dir.write("session.jsonl", &format!("{}\n", ended(SECOND / 2)));
    assert_eq!(send(&dir, json!("Go on.")), "");
}

#[test]
fn a_message_that_is_no_text_is_sent_again_by_hand() {
    let sent = send(&session(), json!({ "type": "shutdown_request" }));
    assert!(sent.contains("NOT SENT") && sent.contains("Send it again"), "{sent}");
}

#[test]
fn it_is_asked_after_each_tool_and_at_each_end() {
    for (event, tool) in [(Event::PostToolUse, "Read"), (Event::PreToolUse, "SubagentHandback"), (Event::SubagentStop, "")] {
        assert!(wiring::hooks_for(event, tool).iter().any(|wired| wired.hook == KEPT.name()), "{event:?}");
    }
}
