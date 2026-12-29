#[path = "../../hook-edit-rules/tests/compare/mod.rs"]
mod compare;

use compare::{both, on_file};
use hook_core::testing::{TempDir, TestCall};
use hook_holder_beat::CHECK;
use hook_parity::Side;
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("repo/a.js", "x();\n");
}

fn edit(side: &Side, session: &str, agent: &str, file: &str) -> Value {
    let mut event = on_file(side, "PreToolUse", "Edit", file, json!({ "old_string": "x", "new_string": "y" }));
    event["session_id"] = Value::from(session);
    if !agent.is_empty() {
        event["agent_id"] = Value::from(agent);
        event["agent_type"] = Value::from("general-purpose");
    }
    event
}

#[test]
fn a_passing_edit_beats_and_claims_as_the_hook_does() {
    let mine = |side: &Side| edit(side, "parity", "", "a.js");
    let store = |side: &Side| edit(side, "parity", "", ".ai/notes.md");
    for (event, beats) in [(&mine as &dyn Fn(&Side) -> Value, true), (&store, false)] {
        let compared = both(CHECK, seed, &[event]);
        if let Some(differs) = &compared.differs {
            panic!("{differs}");
        }
        assert_eq!(compared.javascript.status, 0, "{}", compared.javascript.stderr);
        assert_eq!(compared.wrote.contains("a.js"), beats, "the hold and the claim are compared: {}", compared.wrote);
    }
}

#[test]
fn another_agents_and_another_sessions_file_are_refused_as_the_hook_refuses() {
    let first_agent = |side: &Side| edit(side, "parity", "agent-one", "a.js");
    let second_agent = |side: &Side| edit(side, "parity", "agent-two", "a.js");
    let first_session = |side: &Side| edit(side, "other-session", "", "a.js");
    let second_session = |side: &Side| edit(side, "parity", "", "a.js");
    for events in [[&first_agent as &dyn Fn(&Side) -> Value, &second_agent], [&first_session, &second_session]] {
        let compared = both(CHECK, seed, &events);
        assert_eq!(compared.javascript.status, 2, "the case meant to refuse does: {}", compared.javascript.stderr);
        assert_eq!(compared.differs, None);
    }
}

#[test]
fn a_path_that_climbs_out_of_the_store_is_guarded() {
    let mine = |side: &Side| edit(side, "parity", "", ".ai/../a.js");
    let side = Side::new("rs");
    seed(&side);
    hook_parity::run_rust(CHECK, &{
        let mut payload = mine(&side);
        payload["cwd"] = Value::from(side.repo.clone());
        payload
    }, &side);
    assert!(std::fs::read_dir(format!("{}/holders", side.dir)).unwrap().next().is_some(), "the edit of a.js claims it");
}

#[test]
fn an_edit_with_no_other_writer_keeps_its_budget() {
    let temp = TempDir::new("holder-beat");
    assert!(std::process::Command::new("git").args(["init", "-q"]).arg(temp.path("repo")).status().unwrap().success());
    let file = temp.write("repo/src/a.js", "x();\n");
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "session_id": "s", "tool_input": { "file_path": file } });
    let mut call = TestCall::new(payload).cwd(&temp.path("repo"));
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Ok(value) = std::env::var(name) {
            call = call.env(name, &value);
        }
    }
    let call = call
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
        .env("CLAUDE_KIT_HOLDERS_DIR", &temp.path("holders"))
        .env("USERPROFILE", &temp.path("home"))
        .env("HOME", &temp.path("home"));
    assert!(!call.assert_within(CHECK, CHECK.budget()).unwrap().is_refusal());
}
