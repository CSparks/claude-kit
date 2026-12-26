//! A published kit is no repository: when an agent was added is read from the list the publish writes, and no program
//! starts.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Budget;
use hook_dispatch_guard::CHECK;
use serde_json::json;

#[test]
fn an_agent_added_after_the_session_started_is_named_from_the_published_list() {
    let temp = TempDir::new("dispatch-guard-agent-dates");
    temp.write("kit/agents/newbie.md", "---\nname: newbie\ndescription: x\n---\n");
    temp.write("kit/agents-added.json", "{\"newbie\":1798000000}");
    temp.write("repo/.ai/config.yml", "key: REPO\n");
    let init = std::process::Command::new("git").args(["init", "-q"]).current_dir(temp.path("repo")).status().expect("git");
    assert!(init.success());
    let transcript = temp.write("session.jsonl", "{\"timestamp\":\"2026-01-01T00:00:00.000Z\"}\n");
    let input = json!({ "subagent_type": "claude-kit:newbie", "model": "sonnet", "description": "x", "prompt": "x [read-only: a look]" });
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent", "session_id": "s", "transcript_path": transcript, "tool_input": input });
    let call = TestCall::new(payload)
        .cwd(&temp.path("repo"))
        .env("CLAUDE_KIT_LADDER_ROOT", &temp.path("kit"))
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
        .env("CLAUDE_KIT_HOLDERS_DIR", &temp.path("holders"))
        .env("USERPROFILE", &temp.path("home"))
        .env("HOME", &temp.path("home"));
    let answer = call.assert_within(CHECK, Budget { starts: 0, ..CHECK.budget() }).unwrap();
    let said = format!("{answer:?}");
    assert!(said.contains("was added to the kit (2026-12-23) after this session started (2026-01-01)"), "{said}");
}
