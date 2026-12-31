//! A tool call comes without its permission mode, as the in-process module sends it: the checks judge it in the mode the
//! session's other events name (KIT-T2654).

mod common;

use common::Service;
use serde_json::{json, Value};

#[test]
fn a_call_a_hook_would_change_is_refused_in_auto_mode_and_passes_as_told() {
    let service = Service::start(|_, _| Vec::new());
    let background = |description: &str| {
        let input = json!({ "command": "ping localhost", "description": description, "run_in_background": true });
        let answer = service.send("repo", &json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "Bash", "tool_use_id": "t1", "tool_input": input }));
        answer.unwrap()
    };
    let in_mode = |mode: &str| {
        let ran = json!({ "hook_event_name": "PostToolUse", "session_id": "s1", "permission_mode": mode, "tool_name": "Bash", "tool_input": { "command": "ls" }, "tool_response": {} });
        service.send("repo", &ran).unwrap();
    };
    let changed = |answer: &Value| answer["stdout"].as_str().unwrap().contains("updatedInput");
    let unnamed = background("wait");
    assert!(unnamed["status"] == 0 && changed(&unnamed), "no event named a mode yet: {unnamed}");
    in_mode("auto");
    let refused = background("wait");
    let text = refused["stderr"].as_str().unwrap();
    assert!(refused["status"] == 2 && text.contains("NOT RUN, nothing to ticket"), "{refused}");
    let told: Value = text.lines().find_map(|line| serde_json::from_str(line).ok()).expect("the fields to send");
    let sent_again = background(told["description"].as_str().unwrap());
    assert!(sent_again["status"] == 0 && !changed(&sent_again), "{sent_again}");
    in_mode("default");
    assert!(changed(&background("wait")));
}
