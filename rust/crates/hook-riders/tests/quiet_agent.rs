//! A subagent that hangs is reported to the session that waits on it (KIT-T2530).

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::{wiring, Event};
use hook_riders::CHECKS;
use kit_base::iso_time::iso_string;
use serde_json::{json, Value};

const NAME: &str = "quiet-agent-notice";
const MINUTE: i64 = 60_000;

fn row(kind: &str, minute: i64, message: Value) -> String {
    json!({ "type": kind, "timestamp": iso_string(TEST_NOW_MS + minute * MINUTE), "message": message }).to_string()
}

fn calls(minute: i64, uses: &[(&str, &str, Value)]) -> String {
    let blocks: Vec<Value> = uses.iter().map(|(id, name, input)| json!({ "type": "tool_use", "id": id, "name": name, "input": input })).collect();
    row("assistant", minute, json!({ "stop_reason": "tool_use", "content": blocks }))
}

fn result(minute: i64, id: &str, text: &str, failed: bool) -> String {
    row("user", minute, json!({ "content": [{ "type": "tool_result", "tool_use_id": id, "content": text, "is_error": failed }] }))
}

fn agent(temp: &TempDir, id: &str, rows: &[String]) {
    temp.write(&format!("s1/subagents/agent-{id}.jsonl"), &format!("{}\n", rows.join("\n")));
    temp.write(&format!("s1/subagents/agent-{id}.meta.json"), &json!({ "description": format!("work of {id}") }).to_string());
}

/// What the session is told at `minute` by a hook turn with these fields.
fn turn(temp: &TempDir, minute: i64, extra: Value) -> String {
    let mut payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "session_id": "s1",
        "cwd": temp.path("repo"), "transcript_path": temp.path("s1.jsonl"), "tool_input": {} });
    for (key, value) in extra.as_object().into_iter().flatten() {
        payload[key] = value.clone();
    }
    let call = TestCall::new(payload).env("CLAUDE_KIT_TURN_STATE", &temp.path("state")).now_ms(TEST_NOW_MS + minute * MINUTE);
    let check = CHECKS.iter().find(|check| check.name() == NAME).expect("a listed rider");
    call.run(*check).expect("never a fault").context.unwrap_or_default()
}

fn told(temp: &TempDir, minute: i64) -> String {
    turn(temp, minute, json!({}))
}

#[test]
fn a_call_with_no_result_past_its_ceiling_is_told_once() {
    let temp = TempDir::new("quiet-agent");
    let copy = json!({ "command": "cp target/a.exe target/b.exe", "timeout": 180000 });
    let read = json!({ "file_path": "D:/x/plan.jpg" });
    agent(&temp, "hung", &[result(-1, "r0", "ok", false), calls(0, &[("t1", "Bash", copy), ("t2", "Read", read)])]);
    assert_eq!(told(&temp, 9), "");
    let said = told(&temp, 11);
    assert!(said.contains("AGENT QUIET 11 min: hung \"work of hung\""), "{said}");
    assert!(said.contains("Bash call with no result: cp target/a.exe") && said.contains("TaskStop hung"), "{said}");
    assert!(said.contains("held by a permission prompt"), "{said}");
    assert_eq!(told(&temp, 20), "", "once a silence");
}

#[test]
fn a_step_nothing_followed_is_told() {
    let temp = TempDir::new("quiet-agent");
    agent(&temp, "after", &[calls(0, &[("t1", "Read", json!({ "file_path": "a.rs" }))]), result(0, "t1", "text", false)]);
    let request = json!({ "type": "api-request", "timestamp": iso_string(TEST_NOW_MS) }).to_string();
    agent(&temp, "asked", &[row("user", 0, json!({ "content": "go on" })), request]);
    let said = told(&temp, 10);
    assert!(said.contains("the result of Read (a.rs) arrived and nothing followed"), "{said}");
    assert!(said.contains("a request to the model got no answer"), "{said}");
}

#[test]
fn an_agent_that_works_waits_or_has_ended_is_not_told() {
    let temp = TempDir::new("quiet-agent");
    let slow = json!({ "command": "sh long.sh", "timeout": 600000 });
    agent(&temp, "nested", &[calls(0, &[("t1", "Agent", json!({ "prompt": "look" }))])]);
    agent(&temp, "slowshell", &[calls(8, &[("t1", "Bash", slow)])]);
    agent(&temp, "handed", &[calls(0, &[("h", "SubagentHandback", json!({}))]), result(0, "h", "delivered", false)]);
    agent(&temp, "replied", &[row("assistant", 0, json!({ "stop_reason": "end_turn", "content": [{ "type": "text", "text": "done" }] }))]);
    agent(&temp, "stopped", &[calls(0, &[("t1", "Read", json!({}))]), result(1, "t1", "[Tool call not completed: your task was stopped.]", true)]);
    agent(&temp, "working", &[calls(19, &[("t1", "Read", json!({}))]), result(19, "t1", "text", false)]);
    assert_eq!(told(&temp, 22), "");
}

#[test]
fn a_handback_whose_report_is_longer_than_the_first_read_has_ended() {
    let temp = TempDir::new("quiet-agent");
    let report = json!({ "message": "x".repeat(200_000) });
    agent(&temp, "long", &[calls(0, &[("h", "SubagentHandback", report)]), result(0, "h", "delivered", false)]);
    assert_eq!(told(&temp, 30), "");
}

#[test]
fn a_row_stamped_in_the_past_does_not_turn_the_clock_back() {
    let temp = TempDir::new("quiet-agent");
    let summary = row("user", -40, json!({ "content": "This session is being continued from a previous conversation" }));
    agent(&temp, "compacted", &[result(20, "t0", "ok", false), summary]);
    assert_eq!(told(&temp, 22), "");
    assert!(told(&temp, 31).contains("AGENT QUIET 11 min: compacted"));
}

#[test]
fn a_stop_by_the_orchestrator_ends_the_matter_and_a_subagent_is_never_told() {
    let temp = TempDir::new("quiet-agent");
    agent(&temp, "cut", &[result(0, "t0", "ok", false)]);
    assert_eq!(turn(&temp, 5, json!({ "tool_name": "TaskStop", "tool_input": { "task_id": "cut" } })), "");
    assert_eq!(turn(&temp, 11, json!({ "agent_id": "other" })), "");
    assert_eq!(told(&temp, 12), "");
}

#[test]
fn the_folder_is_looked_at_once_a_minute() {
    let temp = TempDir::new("quiet-agent");
    agent(&temp, "first", &[result(0, "t0", "ok", false)]);
    assert!(told(&temp, 20).contains("first"));
    agent(&temp, "second", &[result(0, "t0", "ok", false)]);
    assert_eq!(told(&temp, 20), "");
    assert!(told(&temp, 21).contains("second"));
}

#[test]
fn the_notice_runs_on_a_prompt_and_after_every_tool() {
    for event in [Event::PostToolUse, Event::UserPromptSubmit] {
        assert!(wiring::hooks_for(event, "").iter().any(|wired| wired.hook == NAME), "{event:?}");
    }
}
