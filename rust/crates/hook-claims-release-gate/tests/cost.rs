//! What the hook costs: no program on any command, and nothing but a text look on one that is not its own.

use hook_claims_release_gate::CHECK;
use hook_core::testing::TestCall;
use hook_core::Budget;
use serde_json::json;

#[test]
fn a_command_that_is_not_its_own_leaves_at_once() {
    for command in ["ls -la", "git status", "cargo build -p x", "grep -n foo a.rs", "node hooks/flush.test.mjs"] {
        for agent in ["subAgent1", ""] {
            let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "agent_id": agent, "tool_input": { "command": command } });
            let verdict = TestCall::new(payload).cwd("/nowhere").assert_within(CHECK, Budget::ORDINARY);
            assert!(!verdict.unwrap().is_refusal(), "{command}");
        }
    }
}
