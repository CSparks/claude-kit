//! A subagent at the wind-down size is told once; the main session is never told about its own size, only about runs
//! that were wasteful.

use std::fs;
use std::io::{Seek, SeekFrom, Write};

use hook_core::testing::{TempDir, TestCall};
use hook_core::Check;
use hook_riders::CHECKS;
use kit_base::Env;
use kit_store::agent_size::{keep_notice, RunCost};
use serde_json::{json, Value};

fn check() -> &'static dyn Check {
    *CHECKS.iter().find(|check| check.name() == "agent-size-notice").expect("wired")
}

fn repo(name: &str) -> TempDir {
    let dir = TempDir::new(name);
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    for folder in ["repo/.git/objects", "repo/.git/refs", "repo/.ai", "session/subagents"] {
        fs::create_dir_all(dir.path(folder)).unwrap();
    }
    dir.write("ladder/.ai/config.yml", "dispatch:\n  agent_size:\n    no_new_work_tokens: 200000\n    wind_down_tokens: 300000\n");
    dir
}

fn step(id: &str, new: u64, read: u64) -> String {
    let usage = json!({ "input_tokens": 0, "cache_creation_input_tokens": new, "cache_read_input_tokens": read, "output_tokens": 5 });
    format!("{}\n", json!({ "type": "assistant", "message": { "id": id, "usage": usage, "content": [] } }))
}

fn said(dir: &TempDir, event: &str, agent: Option<&str>) -> String {
    let mut payload = json!({ "hook_event_name": event, "tool_name": "Bash", "session_id": "S1", "transcript_path": dir.path("session.jsonl") });
    if let Some(agent) = agent {
        payload["agent_id"] = Value::from(agent);
    }
    let call = TestCall::new(payload)
        .cwd(&dir.path("repo"))
        .env("CLAUDE_KIT_TURN_STATE", &dir.path("state"))
        .env("CLAUDE_KIT_LADDER_ROOT", &dir.path("ladder"))
        .build();
    let answer = check().run(&call).unwrap();
    assert!(answer.refusal.is_none(), "no tool is ever blocked");
    format!("{answer:?}")
}

#[test]
fn an_agent_is_told_once_when_it_reaches_the_size() {
    let dir = repo("agent-size-once");
    dir.write("session/subagents/agent-a1.jsonl", &step("m1", 1_000, 298_999));
    assert!(!said(&dir, "PostToolUse", Some("a1")).contains("AGENT SIZE"));
    dir.write("session/subagents/agent-a1.jsonl", &step("m2", 1_000, 299_000));
    let told = said(&dir, "PostToolUse", Some("a1"));
    assert!(told.contains("AGENT SIZE") && told.contains("300k") && told.contains("Handoff") && told.contains("compiling"), "{told}");
    assert!(!said(&dir, "PostToolUse", Some("a1")).contains("AGENT SIZE"), "told once");
}

#[test]
fn a_transcript_of_300_mb_is_judged_within_the_time_budget() {
    let dir = repo("agent-size-big");
    let mut file = fs::File::create(dir.path("session/subagents/agent-a1.jsonl")).unwrap();
    file.seek(SeekFrom::Start(300 * 1024 * 1024)).unwrap();
    write!(file, "\n{}", step("m1", 1_000, 299_000)).unwrap();
    drop(file);
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Bash", "session_id": "S1", "agent_id": "a1", "transcript_path": dir.path("session.jsonl") });
    let call = TestCall::new(payload)
        .cwd(&dir.path("repo"))
        .env("CLAUDE_KIT_TURN_STATE", &dir.path("state"))
        .env("CLAUDE_KIT_LADDER_ROOT", &dir.path("ladder"));
    let answer = call.assert_within(check(), check().budget()).unwrap();
    assert!(answer.refusal.is_none());
}

#[test]
fn a_main_session_at_400k_is_left_alone() {
    let dir = repo("agent-size-main");
    dir.write("session.jsonl", &step("m1", 1_000, 399_000));
    for event in ["PostToolUse", "UserPromptSubmit"] {
        assert!(!said(&dir, event, None).contains("KIT-D254"), "{event}");
    }
}

#[test]
fn a_wasteful_run_is_counted_and_its_line_reaches_the_coordinator_once() {
    let dir = repo("agent-size-cost");
    // The first step builds the context; the second and fourth build it again. A repeated row is the same step.
    let rows = step("m1", 70_000, 0) + &step("m2", 200_000, 1_000) + &step("m3", 60_000, 220_000) + &step("m4", 300_000, 0) + &step("m4", 310_000, 0);
    dir.write("run.jsonl", &rows);
    let cost = RunCost::of(&dir.path("run.jsonl")).expect("steps");
    assert_eq!(cost, RunCost { steps: 4, average_context: (70_000 + 201_000 + 280_000 + 310_000) / 4, reread: 221_000, rebuilds: 2 });
    // Size alone is no waste: only a context built again three times or more is.
    assert!(!cost.wasteful() && !RunCost { average_context: 900_000, ..cost }.wasteful());
    assert!(RunCost { rebuilds: 3, average_context: 1, ..cost }.wasteful());

    let state = dir.path("state");
    keep_notice(&Env::from_pairs([("CLAUDE_KIT_TURN_STATE", state.as_str())]), "S1", "a1", &cost.line("a1"));
    assert!(!said(&dir, "PostToolUse", Some("a2")).contains("WASTEFUL"), "not for another agent");
    let told = said(&dir, "PostToolUse", None);
    assert!(told.contains("AGENT RUN WASTEFUL") && told.contains("4 steps") && told.contains("2 full rebuild"), "{told}");
    assert!(!said(&dir, "UserPromptSubmit", None).contains("WASTEFUL"), "once");
}
