//! A message is held back while the recipient's edits are out.

use std::fs;

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_resume_check::CHECK;
use kit_base::iso_time::iso_string;
use kit_base::Env;
use kit_broker::slots::admitted_edit::mark;
use kit_broker::slots::write_window::Place;
use serde_json::{json, Value};

#[test]
fn a_message_waits_while_the_recipients_edits_are_out() {
    let dir = TempDir::new("open-batch");
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    for folder in ["repo/.git/objects", "repo/.git/refs", "repo/.ai"] {
        fs::create_dir_all(dir.path(folder)).unwrap();
    }
    let row = |content: Value, ago_ms: i64| format!("{}\n", json!({ "timestamp": iso_string(TEST_NOW_MS - ago_ms), "message": { "content": [content] } }));
    let edit = |id: &str, ago_ms: i64| row(json!({ "type": "tool_use", "id": id, "name": "Edit", "input": { "file_path": format!("D:/g/src/{id}.rs") } }), ago_ms);
    let done = |id: &str| row(json!({ "type": "tool_result", "tool_use_id": id, "content": "ok" }), 1_000);
    let said = |rows: String| {
        dir.write("session/subagents/agent-a1.jsonl", &rows);
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "SendMessage", "session_id": "S1",
            "transcript_path": dir.path("session.jsonl"), "tool_input": { "to": "a1", "message": "finish" } });
        let call = TestCall::new(payload).cwd(&dir.path("repo")).build();
        CHECK.run(&call).unwrap().refusal.unwrap_or_default()
    };
    let refused = said(edit("one", 9_000) + &edit("two", 8_000) + &done("one"));
    assert!(refused.contains("NOT SENT") && refused.contains("1 edit(s)") && refused.contains("two.rs"), "{refused}");
    assert_eq!(said(edit("one", 9_000) + &done("one")), "", "all in");
    assert_eq!(said(edit("old", 11 * 60 * 1000)), "", "a hung agent is still reachable");

    // An edit the guard let through is out before its own line reaches the transcript.
    let slots = dir.path("slots");
    let env = Env::from_pairs([("CLAUDE_KIT_BUILD_SLOT_DIR", slots.as_str())]);
    mark("D:/g/src/three.rs", "S1|a1", TEST_NOW_MS, Place { cwd: &dir.path("repo"), env: &env }).unwrap();
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "SendMessage", "session_id": "S1",
        "transcript_path": dir.path("session.jsonl"), "tool_input": { "to": "a1", "message": "finish" } });
    let call = TestCall::new(payload).cwd(&dir.path("repo")).env("CLAUDE_KIT_BUILD_SLOT_DIR", &slots).build();
    dir.write("session/subagents/agent-a1.jsonl", "");
    let refused = CHECK.run(&call).unwrap().refusal.unwrap_or_default();
    assert!(refused.contains("1 edit(s)") && refused.contains("three.rs"), "{refused}");
}
