//! The JavaScript hook and the check on the same payloads, each in its own fixture.

use hook_hand_write_detect::CHECK;
use hook_parity::{Pair, Report, Side};
use serde_json::{json, Value};

const HAND: &str = "export const a = 9;\n";
const WRITER: &str = "node scratch.js";

fn files(side: &Side) {
    side.write("repo/src/a.mjs", "export const a = 1;\n");
    side.write("repo/src/b.mjs", "export const b = 2;\n");
    side.git(&["add", "-A"]);
    side.git(&["-c", "user.email=t@example.com", "-c", "user.name=t", "commit", "-q", "-m", "seed"]);
}

fn adopted(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    files(side);
}

fn payload(side: &Side, event: &str, tool: &str, command: &str) -> Value {
    let mut payload = json!({ "hook_event_name": event, "session_id": "parity", "cwd": side.repo, "tool_name": tool, "tool_use_id": "t1", "tool_input": { "command": command } });
    if event == "PostToolUse" {
        payload["tool_response"] = json!({});
    }
    payload
}

fn agrees(report: Report) -> Report {
    assert_eq!(report.first_difference, None, "{report:#?}");
    report.assert_passes();
    report
}

/// Pre, the files of `writes`, Post; both events compared.
fn call(seed: fn(&Side), tool: &str, command: &str, writes: &[(&str, &str)]) -> Report {
    let pair = Pair::new(seed);
    agrees(pair.compare(CHECK, |s| payload(s, "PreToolUse", tool, command)));
    for side in &pair.sides {
        for (rel, text) in writes {
            side.write(&format!("repo/{rel}"), text);
        }
    }
    agrees(pair.compare(CHECK, |s| payload(s, "PostToolUse", tool, command)))
}

#[test]
fn a_hand_write_is_refused_in_the_same_words() {
    let report = call(adopted, "Bash", WRITER, &[("src/a.mjs", HAND), ("src/new.mjs", HAND)]);
    assert_eq!(report.javascript.status, 2, "{report:#?}");
}

#[test]
fn a_reader_and_an_unchanged_tree_pass() {
    assert_eq!(call(adopted, "Bash", "cat src/a.mjs", &[("src/a.mjs", HAND)]).javascript.status, 0);
    assert_eq!(call(adopted, "PowerShell", WRITER, &[("notes.json", "{}")]).javascript.status, 0);
}

#[test]
fn a_repo_without_a_store_passes() {
    assert_eq!(call(files, "Bash", WRITER, &[("src/a.mjs", HAND)]).javascript.status, 0);
}

#[test]
fn a_payload_missing_a_field_or_for_another_tool_passes() {
    let pair = Pair::new(adopted);
    agrees(pair.compare(CHECK, |s| json!({ "hook_event_name": "PreToolUse", "cwd": s.repo, "tool_name": "Bash", "tool_input": { "command": WRITER } })));
    agrees(pair.compare(CHECK, |s| payload(s, "PostToolUse", "Bash", WRITER)));
    agrees(pair.compare(CHECK, |s| json!({ "hook_event_name": "PostToolUse", "session_id": "parity", "cwd": s.repo, "tool_name": "Read", "tool_input": {} })));
}
