use hook_core::testing::{TempDir, TestCall};
use hook_parity::{Pair, Side};
use hook_progress::CHECK;
use serde_json::{json, Value};

const CONFIG: &str = "ids:\n  key: \"T\"\n";

fn payload(side: &Side, event: &str, command: &str) -> Value {
    json!({ "hook_event_name": event, "session_id": "parity", "cwd": side.repo, "tool_name": "Bash", "tool_input": { "command": command } })
}

/// The rows of a fixture's progress file without the two facts of the fixture: the time and the folder.
fn rows(side: &Side) -> Vec<Value> {
    let text = std::fs::read_to_string(format!("{}/.ai/agents-progress.jsonl", side.repo)).unwrap_or_default();
    text.lines()
        .map(|line| {
            let mut row: Value = serde_json::from_str(line).expect("a row");
            ["ts", "startedAt", "repo"].iter().for_each(|key| {
                row.as_object_mut().expect("an object").remove(*key);
            });
            row
        })
        .collect()
}

#[test]
fn a_build_is_published_ended_and_swept_as_the_hook_does_it() {
    let pair = Pair::new(|side| side.write("repo/.ai/config.yml", CONFIG));
    let steps = [
        ("Stop", ""),
        ("PreToolUse", "cargo test -p x"),
        ("PreToolUse", "ls"),
        ("PostToolUse", "cargo test -p x"),
        ("PreToolUse", "cargo build"),
        ("Stop", ""),
        ("SubagentStop", ""),
    ];
    for (event, command) in steps {
        let report = pair.compare(CHECK, |side| payload(side, event, command));
        assert_eq!((report.rust.status, report.rust.stdout.as_str()), (report.javascript.status, report.javascript.stdout.as_str()));
        assert_eq!(rows(&pair.sides[1]), rows(&pair.sides[0]), "after {event} {command}");
    }
    assert_eq!(rows(&pair.sides[1]).len(), 4);
}

#[test]
fn an_ordinary_call_and_a_stop_with_nothing_running_start_nothing() {
    let repo = TempDir::new("progress");
    repo.write(".ai/config.yml", CONFIG);
    for event in [
        json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "ls" } }),
        json!({ "hook_event_name": "Stop", "session_id": "s" }),
    ] {
        TestCall::new(event).cwd(&repo.path("")).assert_within(CHECK, CHECK.budget()).expect("judged");
    }
    assert!(!std::path::Path::new(&repo.path(".ai/agents-progress.jsonl")).exists());
}
