//! An agent stop is answered before its bookkeeping, and the session's next event still finds it done (KIT-T2411).

mod common;

use common::{with_stand_ins, Service};
use hook_core::{Call, Event};
use hook_service::event;
use hook_service::hooks::ported;
use serde_json::{json, Value};

fn no_tickets(_: &Call, _: &[Value]) -> Vec<String> {
    Vec::new()
}

/// A service with the real roster and passing stand-ins for the other hooks, an agent in flight and its stop event.
fn stopping() -> (Service, Value) {
    let roster = ported().into_iter().filter(|check| check.name() == "agent-roster").collect();
    let service = Service::with(with_stand_ins(roster, &[(Event::SubagentStop, ""), (Event::PreToolUse, "Bash")]), no_tickets);
    let row = json!({ "ts": "2026-01-02T01:04:05.678Z", "id": "a1", "status": "in-flight", "model": "opus" });
    service.dir.write("repo/.ai/agents.jsonl", &format!("{row}\n"));
    // Long enough that the bookkeeping is still under way when an event sent right after the answer arrives.
    let said = json!({ "type": "assistant", "message": { "id": "m1", "model": "claude-opus-5-6", "usage": { "input_tokens": 7, "output_tokens": 5 }, "content": [{ "type": "text", "text": "x".repeat(200) }] } });
    let transcript = service.dir.write("home/projects/p/s1/subagents/agent-a1.jsonl", &format!("{said}\n").repeat(20_000));
    let stop = json!({ "hook_event_name": "SubagentStop", "session_id": "s1", "agent_id": "a1", "agent_transcript_path": transcript });
    (service, stop)
}

fn last_row(service: &Service) -> String {
    let rows = std::fs::read_to_string(service.dir.path("repo/.ai/agents.jsonl")).expect("the roster");
    rows.lines().last().unwrap_or("").to_string()
}

#[test]
fn the_next_event_of_the_session_finds_the_stopped_agent_closed() {
    let (service, stop) = stopping();
    let holders = service.dir.path("holders");
    let set = [("CLAUDE_KIT_HOLDERS_DIR", holders.as_str())];
    service.send_with("repo", &stop, &set).expect("the stop is answered");
    let next = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "agent_id": "a2", "tool_name": "Bash", "tool_input": { "command": "ls" } });
    service.send_with("repo", &next, &set).expect("the next event is answered");
    assert!(last_row(&service).contains("\"status\":\"done\""), "{}", last_row(&service));
}

#[test]
fn with_no_service_the_bookkeeping_is_done_before_the_answer() {
    let (service, stop) = stopping();
    let holders = service.dir.path("holders");
    let body = service.body("repo", &stop, &[("CLAUDE_KIT_HOLDERS_DIR", holders.as_str())]);
    let reply = event::answer(&service.server.host, "SubagentStop", &body);
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert!(last_row(&service).contains("\"status\":\"done\""), "{}", last_row(&service));
}
