#[path = "../../hook-edit-rules/tests/compare/mod.rs"]
mod compare;

use compare::{both, on_file};
use hook_core::testing::{TempDir, TestCall};
use hook_parity::Side;
use hook_tool_write_record::CHECK;
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("repo/a.js", "export const A = 1;\n");
    side.write("loose/message.txt", "a commit message\n");
}

#[test]
fn the_ledgers_are_written_as_the_hook_writes_them() {
    let created = |side: &Side| {
        let mut event = on_file(side, "PostToolUse", "Write", "a.js", json!({ "content": "export const A = 1;\n" }));
        event["tool_response"] = json!({ "type": "create" });
        event
    };
    let edited = |side: &Side| on_file(side, "PostToolUse", "Edit", "a.js", json!({ "old_string": "A = 0", "new_string": "A = 1" }));
    let foreign = |side: &Side| on_file(side, "PostToolUse", "Edit", "a.js", json!({ "old_string": "x", "new_string": "not there" }));
    let failed = |side: &Side| on_file(side, "PostToolUseFailure", "Edit", "a.js", json!({ "old_string": "x", "new_string": "y" }));
    let loose = |side: &Side| {
        let input = json!({ "file_path": format!("{}/loose/message.txt", side.dir), "content": "a commit message\n" });
        json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "tool_input": input })
    };
    let cases: [&dyn Fn(&Side) -> Value; 5] = [&created, &edited, &foreign, &failed, &loose];
    for (index, event) in cases.iter().enumerate() {
        let compared = both(CHECK, seed, &[*event]);
        assert_eq!(compared.differs, None, "case {index}");
        assert_eq!(compared.javascript.status, 0);
        // A failed edit records nothing; every other case leaves its entry to compare.
        assert_eq!(compared.wrote.contains("a.js") || compared.wrote.contains("message.txt"), index != 3, "case {index}: {}", compared.wrote);
    }
}

#[test]
fn a_landed_edit_keeps_its_budget() {
    let temp = TempDir::new("tool-write-record");
    assert!(std::process::Command::new("git").args(["init", "-q"]).arg(temp.path("repo")).status().unwrap().success());
    temp.write("repo/.ai/config.yml", "");
    let file = temp.write("repo/src/a.js", "export const A = 1;\n");
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Edit", "session_id": "s", "tool_input": { "file_path": file, "old_string": "x", "new_string": "A = 1" } });
    let mut call = TestCall::new(payload).cwd(&temp.path("repo"));
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Ok(value) = std::env::var(name) {
            call = call.env(name, &value);
        }
    }
    let call = call.env("CLAUDE_KIT_TURN_STATE", &temp.path("state")).env("USERPROFILE", &temp.path("home")).env("HOME", &temp.path("home"));
    call.assert_within(CHECK, CHECK.budget()).unwrap();
}
