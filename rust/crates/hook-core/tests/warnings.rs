//! A warning reaches the agent whichever way the call ends; a note reaches the log alone.

use hook_core::outcome::{outcome_of, Outcome, PASSED, REFUSED};
use hook_core::testing::TestCall;
use hook_core::{Answer, Call, Check, Verdict};
use serde_json::{json, Value};

struct Named;

impl Check for Named {
    fn name(&self) -> &'static str {
        "named"
    }

    fn check_id(&self) -> &'static str {
        "named"
    }

    fn run(&self, _: &Call) -> Verdict {
        Ok(Answer::pass())
    }
}

fn ended(event: &str, answer: Answer) -> Outcome {
    let call = TestCall::new(json!({ "hook_event_name": event, "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "ls" } })).build();
    outcome_of(&Named, Ok(answer), &call, &|_| Vec::new())
}

fn context(outcome: &Outcome) -> String {
    let document: Value = serde_json::from_str(&outcome.stdout).unwrap_or_default();
    document["hookSpecificOutput"]["additionalContext"].as_str().unwrap_or("").to_string()
}

#[test]
fn a_call_that_goes_on_carries_its_warning_in_the_context() {
    let passed = ended("PreToolUse", Answer::pass().context("told").warn("\nmind this\n").note("for the log"));
    assert_eq!((passed.status, context(&passed).as_str(), passed.stderr.as_str()), (PASSED, "told\nmind this", "for the log"));
    assert_eq!(ended("PreToolUse", Answer::pass().warn("\n")), Outcome::default(), "an empty warning says nothing");
}

#[test]
fn a_refusal_carries_its_warning_before_it() {
    let refused = ended("PreToolUse", Answer::refuse("BLOCKED").warn("mind this\n"));
    assert_eq!((refused.status, refused.stdout.as_str(), refused.stderr.as_str()), (REFUSED, "", "mind this\nBLOCKED"));
}

#[test]
fn an_event_without_context_keeps_the_warning_for_the_log() {
    let stop = ended("Stop", Answer::pass().warn("mind this\n"));
    assert_eq!((stop.status, stop.stdout.as_str(), stop.stderr.as_str()), (PASSED, "", "mind this\n"));
}
