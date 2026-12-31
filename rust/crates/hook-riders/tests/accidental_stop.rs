//! A stop from the phone app that came with a message is told as an accident, with the agents to resume (KIT-T2537). The rows
//! have the shape Claude Code 2.1.358 writes.

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::{wiring, Event};
use hook_riders::CHECKS;
use kit_base::iso_time::iso_string;
use serde_json::{json, Value};

const NAME: &str = "accidental-stop";
const SECOND: i64 = 1000;

fn killed(id: &str, summary: &str) -> Value {
    json!({ "type": "queue-operation", "operation": "enqueue", "timestamp": iso_string(TEST_NOW_MS - 24),
        "content": format!("<task-notification>\n<task-id>{id}</task-id>\n<tool-use-id>t</tool-use-id>\n<status>killed</status>\n<summary>{summary}</summary>\n</task-notification>") })
}

fn agent(id: &str, task: &str) -> Value {
    killed(id, &format!("Task \"{task}\" was stopped by the user or by the app connected to this session."))
}

fn from_the_app() -> Value {
    json!({ "type": "system", "subtype": "informational", "level": "notice", "timestamp": iso_string(TEST_NOW_MS - 22),
        "content": "Background tasks stopped from Remote Control: \u{201c}x\u{201d}" })
}

fn interrupted() -> Value {
    json!({ "type": "user", "timestamp": iso_string(TEST_NOW_MS), "interruptedMessageId": "m1",
        "message": { "role": "user", "content": [{ "type": "text", "text": "[Request interrupted by user for tool use]" }] } })
}

/// A session whose transcript ends on `rows`, with the transcripts of agents a1 and a2.
fn session(rows: &[Value]) -> TempDir {
    let temp = TempDir::new("accidental-stop");
    let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
    temp.write("s1.jsonl", &text);
    for id in ["a1", "a2"] {
        temp.write(&format!("s1/subagents/agent-{id}.jsonl"), "");
    }
    temp
}

/// What the session is told with the message `words`, sent `after_ms` behind the stop.
fn told(temp: &TempDir, after_ms: i64, words: &str) -> String {
    let payload = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s1", "prompt": words, "cwd": temp.path(""), "transcript_path": temp.path("s1.jsonl") });
    let call = TestCall::new(payload).env("CLAUDE_KIT_TURN_STATE", &temp.path("state")).now_ms(TEST_NOW_MS + after_ms);
    let check = CHECKS.iter().find(|check| check.name() == NAME).expect("a listed rider");
    call.run(*check).expect("never a fault").context.unwrap_or_default()
}

fn two_ended() -> TempDir {
    session(&[agent("a1", "[Opus 5.6] Roads"), agent("a2", "[Sonnet 5.6] Corners"), killed("b9", "Background command \"x\" was stopped"), from_the_app(), interrupted()])
}

#[test]
fn a_message_a_second_after_the_stop_names_every_agent_once() {
    let temp = two_ended();
    let said = told(&temp, SECOND, "And the ribbon cable?");
    assert!(said.contains("came 1.0 s after") && said.contains("ended 2 agent(s)") && said.contains("Resume every one of them this turn"), "{said}");
    assert!(said.contains("a1 \"[Opus 5.6] Roads\"") && said.contains("a2 \"[Sonnet 5.6] Corners\"") && !said.contains("b9"), "{said}");
    assert_eq!(told(&temp, 2 * SECOND, "And this."), "", "one stop is told once");
}

/// On a loaded machine the hooks of the message run seconds after it.
#[test]
fn hooks_that_run_late_still_tell_it() {
    assert!(told(&two_ended(), 3 * SECOND + 100, "And this.").contains("a1"));
}

#[test]
fn a_message_a_minute_after_the_stop_leaves_it_standing() {
    assert_eq!(told(&two_ended(), 6 * SECOND, "Now do this instead."), "");
    assert_eq!(told(&two_ended(), 60 * SECOND, "Now do this instead."), "");
}

/// The notice of an ended agent begins a turn by itself, with no word of his.
#[test]
fn a_stop_alone_leaves_it_standing() {
    assert_eq!(told(&two_ended(), SECOND, "<task-notification>\n<task-id>a1</task-id>\n<status>killed</status>\n</task-notification>"), "");
}

#[test]
fn a_stop_that_ended_no_agent_says_nothing() {
    assert_eq!(told(&session(&[from_the_app(), interrupted()]), SECOND, "Go on."), "");
    assert_eq!(told(&session(&[interrupted()]), SECOND, "Go on."), "");
}

#[test]
fn a_stop_at_the_keyboard_and_an_earlier_slip_say_nothing() {
    let at_the_keyboard = session(&[agent("a1", "Roads"), interrupted()]);
    assert_eq!(told(&at_the_keyboard, SECOND, "Go on."), "");
    let mut later = interrupted();
    later["timestamp"] = iso_string(TEST_NOW_MS + 60 * SECOND).into();
    let earlier = session(&[agent("a1", "Roads"), from_the_app(), interrupted(), later]);
    assert_eq!(told(&earlier, 61 * SECOND, "Go on."), "");
}

#[test]
fn it_is_asked_at_each_prompt() {
    assert!(wiring::hooks_for(Event::UserPromptSubmit, "").iter().any(|wired| wired.hook == NAME));
}
