//! The port and hooks/dispatch-label.mjs on the same calls, and what an ordinary call costs.

use hook_core::testing::{TempDir, TestCall};
use hook_dispatch_label::CHECK;
use hook_parity::{check_cases, kit_root, tool_call};
use serde_json::json;

#[test]
fn the_port_answers_as_the_hook_does() {
    let reports = check_cases(
        CHECK,
        |side| {
            side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        },
        &[
            tool_call("Agent", json!({ "description": "fix the lap counter", "prompt": "[job: fix] fix it", "subagent_type": "general-purpose" })),
            tool_call("Agent", json!({ "description": "[Opus 5.0] fix it", "prompt": "fix it", "model": "sonnet" })),
            tool_call("Agent", json!({ "prompt": "no description", "model": "opus" })),
            tool_call("Task", json!({})),
            json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent" }),
        ],
    );
    assert_eq!(reports[0].javascript.status, 2, "the case meant to refuse does");
    for report in &reports {
        report.assert_passes();
    }
}

#[test]
fn an_ordinary_dispatch_starts_no_program() {
    let home = TempDir::new("dispatch-label");
    home.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let event = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "Agent", "tool_use_id": "t1",
        "tool_input": { "description": "look", "prompt": "[job: research] look", "model": "haiku" } });
    let call = TestCall::new(event).cwd(&home.path("repo")).kit_root(&kit_root()).env("CLAUDE_HOME", &home.path("home"));
    call.assert_within(CHECK, CHECK.budget()).expect("the check runs");
}
