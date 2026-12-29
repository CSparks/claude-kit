//! An event answered in two parts: what the harness waits for, then the bookkeeping behind the answer.

use std::sync::Mutex;

use hook_core::run::Part;
use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Call, Check, Event, Runner, Verdict};
use serde_json::json;

static RAN: Mutex<Vec<&str>> = Mutex::new(Vec::new());

struct Stand {
    name: &'static str,
    later: bool,
}

impl Check for Stand {
    fn name(&self) -> &'static str {
        self.name
    }

    fn check_id(&self) -> &'static str {
        "whole-hook"
    }

    fn after_answer(&self, event: Event) -> bool {
        self.later && event == Event::SubagentStop
    }

    fn run(&self, call: &Call) -> Verdict {
        RAN.lock().unwrap().push(self.name);
        Ok(if call.agent().is_empty() { Answer::pass() } else { Answer::pass().note(&format!("{}\n", self.name)) })
    }
}

#[test]
fn the_bookkeeping_is_left_out_of_the_answer_and_run_by_itself() {
    let dir = TempDir::new("parts");
    let call = TestCall::new(json!({ "hook_event_name": "SubagentStop", "session_id": "s", "agent_id": "a1" }))
        .cwd(&dir.path(""))
        .env("CLAUDE_KIT_TURN_STATE", &dir.path("state"))
        .env("CLAUDE_KIT_REGISTRY", &dir.path("registry.json"))
        .env("CLAUDE_HOME", &dir.path("home"))
        .build();
    // Every check wired to the event, as stand-ins: the roster's is the one that waits.
    let wired: Vec<&str> = Runner::new(Vec::new()).unported(Event::SubagentStop, "");
    let checks: Vec<&'static dyn Check> =
        wired.iter().map(|name| Box::leak(Box::new(Stand { name, later: *name == "agent-roster" })) as &'static dyn Check).collect();
    let runner = Runner::new(checks);
    assert!(runner.has_after_answer(&call));
    let now = runner.answer_part(&call, Part::Now).expect("answered");
    assert!(!RAN.lock().unwrap().contains(&"agent-roster") && !now.outcome.stderr.contains("agent-roster"));
    assert!(RAN.lock().unwrap().contains(&"blocks-hit-check"), "a rider that may hold the stop answers with it");
    RAN.lock().unwrap().clear();
    let after = runner.answer_part(&call, Part::After).expect("answered");
    let ran = RAN.lock().unwrap().clone();
    assert_eq!(ran, ["agent-roster"], "wired: {wired:?}");
    assert!(after.outcome.stderr.contains("agent-roster"), "{}", after.outcome.stderr);
    assert!(after.runs.iter().all(|run| run.hook == "agent-roster"), "no second whole-event row");
}
