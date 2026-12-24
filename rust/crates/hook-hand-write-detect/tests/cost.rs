//! What one call costs in this checkout: elapsed time and the git processes started. Turn state is a scratch folder, so
//! the run reads the tree and writes nothing of the repo's. Run by name with `--ignored --nocapture`.

use std::time::Instant;

use hook_core::testing::{TempDir, TestCall};
use hook_hand_write_detect::CHECK;
use serde_json::json;

fn run(event: &str, command: &str, scratch: &TempDir) {
    let trace = scratch.path(&format!("trace-{event}-{}", command.len()));
    let payload = json!({ "hook_event_name": event, "session_id": "cost", "tool_use_id": "c1", "tool_name": "Bash", "tool_input": { "command": command }, "tool_response": {} });
    let repo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let repo = std::fs::canonicalize(repo).expect("repo").to_string_lossy().trim_start_matches(r"\\?\").to_string();
    let mut call = TestCall::new(payload).cwd(&repo).now_ms(kit_base::Clock::system().now_ms);
    for (name, value) in kit_base::Env::from_process().iter() {
        call = call.env(name, value);
    }
    let call = call.env("CLAUDE_KIT_TURN_STATE", &scratch.path("state")).env("GIT_TRACE", &trace);
    let started = Instant::now();
    let answer = call.run(CHECK).expect("the check ran");
    let elapsed = started.elapsed().as_millis();
    let log = std::fs::read_to_string(&trace).unwrap_or_default();
    let starts: Vec<&str> = log.lines().filter_map(|line| line.split("trace: built-in: ").nth(1)).collect();
    println!("{event} `{command}`: {elapsed} ms, {} git processes, refused: {}", starts.len(), answer.refusal.is_some());
    for start in starts {
        println!("    {}", &start[..start.len().min(120)]);
    }
}

#[test]
#[ignore = "measures this checkout; run by name"]
fn one_call_in_this_checkout() {
    let scratch = TempDir::new("cost");
    run("PreToolUse", "cat README.md", &scratch);
    run("PreToolUse", "node scratch.js", &scratch);
    run("PostToolUse", "node scratch.js", &scratch);
}
