//! A long build hold is told to the main thread of its session, once (KIT-T2339).

use hook_broken_crate_notice::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_core::Check;
use serde_json::json;

fn call(slots: &TempDir, session: &str, agent: &str) -> TestCall {
    TestCall::new(json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "session_id": session, "agent_id": agent }))
        .cwd(&slots.path(""))
        .env("CLAUDE_KIT_BUILD_SLOT_DIR", &slots.path(""))
}

fn told(slots: &TempDir, session: &str, agent: &str) -> String {
    format!("{:?}", call(slots, session, agent).run(CHECK).expect("never a fault"))
}

#[test]
fn the_main_thread_of_the_session_is_told_once() {
    let slots = TempDir::new("long-hold");
    assert!(!told(&slots, "S1", "").contains("held"), "no folder");
    slots.write("long-hold-notices/S1--slot-9.notice", "a build long over has held its folder\n");
    slots.write("long-hold-notices/S1--slot-8.notice", "a build now testing has held its folder\n");
    slots.write("slot-8", r#"{"phase":"running"}"#);
    assert!(!told(&slots, "S1", "").contains("held"), "its build is over, or holds the folder no longer");
    assert!(!std::path::Path::new(&slots.path("long-hold-notices/S1--slot-9.notice")).exists(), "dropped");
    slots.write("slot-1", r#"{"phase":"compiling"}"#);
    slots.write("long-hold-notices/S1--slot-1.notice", "a build has held its folder\n");
    assert!(!told(&slots, "S1", "agentA").contains("held"), "an agent is not told");
    assert!(!told(&slots, "S2", "").contains("held"), "another session is not told");
    let answer = call(&slots, "S1", "").assert_within(CHECK, CHECK.budget()).expect("told");
    assert!(!answer.is_refusal(), "a notice blocks nothing");
    assert!(format!("{answer:?}").contains("a build has held its folder"), "{answer:?}");
    assert!(!told(&slots, "S1", "").contains("held"), "once");
    slots.write("long-hold-notices/S1--asset-a1.notice", "an asset hand-back lacks its lines\n");
    assert!(told(&slots, "S1", "").contains("lacks its lines"), "a notice about no hold is told as it is");
}
