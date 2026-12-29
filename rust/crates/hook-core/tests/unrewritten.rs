//! Under auto mode no changed input leaves the kit: the call is refused with the fields to send.

use hook_core::outcome::{Outcome, PASSED, REFUSED};
use hook_core::testing::TestCall;
use hook_core::unrewritten::under_auto;
use hook_core::Event;
use serde_json::{json, Value};

fn judged(mode: &str, updated: Value) -> Outcome {
    let payload = json!({ "hook_event_name": "PreToolUse", "permission_mode": mode, "tool_name": "Bash", "tool_input": { "command": "ls", "description": "list" } });
    let call = TestCall::new(payload).build();
    let stdout = json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "updatedInput": updated, "additionalContext": "noted" } }).to_string();
    under_auto(&call.payload, Event::PreToolUse, Outcome { status: PASSED, stdout, ..Outcome::default() })
}

#[test]
fn a_changed_input_is_refused_with_what_to_send() {
    let tagged = json!({ "command": "ls", "description": "[Opus] list" });
    let held = judged("auto", tagged.clone());
    assert_eq!(held.status, REFUSED);
    assert!(held.stderr.contains(r#"{"description":"[Opus] list"}"#) && held.stderr.contains("noted"), "{}", held.stderr);
    assert!(!held.stdout.contains("updatedInput"));
    assert!(judged("default", tagged).stdout.contains("updatedInput"), "other modes keep the change");
}

#[test]
fn an_input_changed_to_itself_passes_without_it() {
    let passed = judged("auto", json!({ "command": "ls", "description": "list" }));
    assert_eq!(passed.status, PASSED);
    assert!(!passed.stdout.contains("updatedInput") && passed.stdout.contains("noted"), "{}", passed.stdout);
}
