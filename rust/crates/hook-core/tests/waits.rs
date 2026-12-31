//! A check that waits is charged for its own work alone; the row of the whole event keeps the wait.

use std::thread;
use std::time::Duration;

use hook_core::runs::WHOLE_EVENT;
use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Call, Check, Runner, Verdict};
use serde_json::json;

const WAIT_MS: u32 = 200;

struct Waits;

impl Check for Waits {
    fn name(&self) -> &'static str {
        "workflow-gate"
    }

    fn check_id(&self) -> &'static str {
        "whole-hook"
    }

    fn run(&self, _: &Call) -> Verdict {
        thread::sleep(Duration::from_millis(WAIT_MS.into()));
        Ok(Answer::pass())
    }

    fn waited_ms(&self, _: &Call) -> u32 {
        WAIT_MS
    }
}

#[test]
fn a_wait_is_in_the_event_and_not_in_the_check() {
    let home = TempDir::new("waits");
    let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "Workflow", "tool_input": { "script": "x" } }))
        .cwd(&home.path("repo"))
        .env("CLAUDE_KIT_TURN_STATE", &home.path("state"))
        .env("CLAUDE_KIT_REAP_STAMP_DIR", &home.path("reap"))
        .env("CLAUDE_HOME", &home.path("home"))
        .env("CLAUDE_KIT_REGISTRY", &home.path("registry.json"))
        .env("HOME", &home.path("home"))
        .env("USERPROFILE", &home.path("home"));
    let runs = Runner::new(vec![&Waits]).answer(&call.build()).unwrap().runs;
    let ms = |hook: &str| runs.iter().find(|run| run.hook == hook).unwrap().ms;
    assert!(ms("workflow-gate") < f64::from(WAIT_MS), "{runs:?}");
    assert!(ms(WHOLE_EVENT) >= f64::from(WAIT_MS), "{runs:?}");
}
