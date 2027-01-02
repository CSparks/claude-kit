//! A large agent gets no new job; what stops, corrects or answers still reaches it.

use std::fs;
use std::io::{Seek, SeekFrom, Write};

use hook_core::testing::{TempDir, TestCall};
use hook_resume_check::CHECK;
use kit_store::tickets::dispatch_ladder::parse_ladder;
use serde_json::{json, Value};

fn repo(name: &str) -> TempDir {
    let dir = TempDir::new(name);
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    for folder in ["repo/.git/objects", "repo/.git/refs", "repo/.ai", "session/subagents"] {
        fs::create_dir_all(dir.path(folder)).unwrap();
    }
    dir.write("ladder/.ai/config.yml", "dispatch:\n  agent_size:\n    no_new_work_tokens: 200000\n    wind_down_tokens: 300000\n");
    dir.write("repo/.ai/agents.jsonl", &format!("{}\n", json!({ "id": "a1", "status": "in-flight", "model": "opus", "tickets": ["KIT-T1"] })));
    dir
}

/// A step of `context` tokens, its output tokens and the large result behind it counting for nothing.
fn step(context: u64, block: Value) -> String {
    let usage = json!({ "input_tokens": 10, "cache_creation_input_tokens": 990, "cache_read_input_tokens": context - 1000, "output_tokens": 50_000 });
    let reply = json!({ "type": "assistant", "message": { "id": "m1", "usage": usage, "content": [block] } });
    let result = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": "x".repeat(400_000) }] } });
    format!("{reply}\n{result}\n")
}

fn working(context: u64) -> String {
    step(context, json!({ "type": "tool_use", "id": "t1", "name": "Read", "input": {} }))
}

fn ended(context: u64) -> String {
    step(context, json!({ "type": "tool_use", "id": "t1", "name": "SubagentHandback", "input": {} }))
}

fn call_of(dir: &TempDir, message: &str) -> TestCall {
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "SendMessage", "session_id": "S1",
        "transcript_path": dir.path("session.jsonl"), "tool_input": { "to": "a1", "message": message } });
    TestCall::new(payload)
        .cwd(&dir.path("repo"))
        .env("CLAUDE_KIT_TURN_STATE", &dir.path("state"))
        .env("CLAUDE_KIT_LADDER_ROOT", &dir.path("ladder"))
}

fn send(dir: &TempDir, message: &str) -> String {
    call_of(dir, message).run(CHECK).unwrap().refusal.unwrap_or_default()
}

#[test]
fn a_new_job_is_refused_from_the_limit_and_not_below_it() {
    let dir = repo("too-large-limit");
    let said = |rows: String, message: &str| {
        dir.write("session/subagents/agent-a1.jsonl", &rows);
        send(&dir, message)
    };
    assert_eq!(said(ended(199_999), "now build the next thing"), "");
    let refused = said(ended(200_000), "now build the next thing");
    assert!(refused.contains("NOT SENT") && refused.contains("200k tokens") && refused.contains("fresh agent") && refused.contains("Handoff"), "{refused}");
    for job in ["Next: KIT-T2, the same way.", "[job: fix] also the other one", "[job: fix] the next one [stop: when its test passes]"] {
        assert!(said(working(250_000), job).contains("NOT SENT"), "{job}");
    }
}

#[test]
fn the_kit_own_table_sets_both_sizes() {
    let table = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.ai/config.yml")).unwrap();
    let sizes = parse_ladder(&table).agent_size;
    assert_eq!((sizes.no_new_work, sizes.wind_down), (Some(200_000), Some(300_000)));
}

#[test]
fn a_correction_a_stop_and_an_answer_reach_a_large_agent() {
    let dir = repo("too-large-passes");
    let said = |rows: String, message: &str| {
        dir.write("session/subagents/agent-a1.jsonl", &rows);
        send(&dir, message)
    };
    for message in ["The test name is wrong, use the other one.", "KIT-T1: keep the old flag.", "Stop."] {
        assert_eq!(said(working(250_000), message), "", "at work: {message}");
    }
    for message in ["[correction] the count is off by one", "[answer] yes, the second", "[stop] end now", "[write-handoff] write it in KIT-T2"] {
        assert_eq!(said(ended(250_000), message), "", "handed back: {message}");
    }
}

#[test]
fn a_transcript_of_300_mb_is_judged_by_its_end_within_the_time_budget() {
    let dir = repo("too-large-big");
    let mut file = fs::File::create(dir.path("session/subagents/agent-a1.jsonl")).unwrap();
    file.seek(SeekFrom::Start(300 * 1024 * 1024)).unwrap();
    write!(file, "\n{}", ended(250_000)).unwrap();
    drop(file);
    let answer = call_of(&dir, "one more thing").assert_within(CHECK, CHECK.budget()).unwrap();
    assert!(answer.refusal.unwrap_or_default().contains("NOT SENT"));
}
