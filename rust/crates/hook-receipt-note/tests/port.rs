use hook_core::testing::{TempDir, TestCall};
use hook_parity::{Pair, Side};
use hook_receipt_note::CHECK;
use serde_json::{json, Value};

const USER: &str = "{\"type\":\"user\",\"timestamp\":\"2020-01-01T00:00:00.000Z\",\"message\":{\"role\":\"user\",\"content\":\"do it\"}}\n";

fn payload(side: &Side, tool: &str, command: &str) -> Value {
    json!({ "hook_event_name": "PostToolUse", "session_id": "parity", "cwd": side.repo, "tool_name": tool,
        "transcript_path": format!("{}/turn.jsonl", side.repo), "tool_input": { "command": command } })
}

/// Commit times differ by fixture, so a note's shas do; the state file holds them too.
fn without_shas(text: &str) -> String {
    text.split(|c: char| c == ' ' || c == '\\').filter(|w| w.len() < 7 || !w.bytes().all(|b| b.is_ascii_hexdigit())).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_landing_is_listed_once_as_the_hook_lists_it() {
    let pair = Pair::new(|side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"T\"\n");
        side.write("repo/turn.jsonl", USER);
        side.write("repo/a.rs", "one\n");
    });
    for side in &pair.sides {
        side.git(&["add", "a.rs"]);
        side.git(&["-c", "user.email=a@b", "-c", "user.name=a", "commit", "-qm", "one (implements T-T001)"]);
    }
    let first = pair.compare(CHECK, |side| payload(side, "Bash", "git commit -m one"));
    assert!(first.javascript.stdout.contains("RECEIPT"), "{}", first.javascript.stdout);
    assert_eq!(without_shas(&first.rust.stdout), without_shas(&first.javascript.stdout));
    for (tool, command) in [("Agent", ""), ("Bash", "git push"), ("Bash", "ls")] {
        let again = pair.compare(CHECK, |side| payload(side, tool, command));
        assert_eq!((again.javascript.stdout.as_str(), again.rust.stdout.as_str()), ("", ""), "{tool} {command}");
    }
}

#[test]
fn an_ordinary_call_starts_nothing() {
    let repo = TempDir::new("receipt");
    repo.write(".ai/config.yml", "ids:\n  key: \"T\"\n");
    let call = json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "git status" } });
    TestCall::new(call).cwd(&repo.path("")).assert_within(CHECK, hook_core::Budget::ORDINARY).expect("judged");
}
