use hook_core::merge::{merge, Row};
use hook_core::outcome::outcome_of;
use hook_core::testing::{TempDir, TestCall};
use hook_core::{judged, Check, Event};
use hook_parity::{check_cases, check_shell_hook, compare, tool_call};
use hook_row_tag::CHECK;
use serde_json::{json, Value};

const TURN: &str = "{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"model\":\"claude-opus-5-5\",\"content\":[]}}\n";

#[test]
fn the_rows_are_labelled_as_the_hook_labels_them() {
    let background = |command: &str, description: &str| tool_call("Bash", json!({ "command": command, "description": description, "run_in_background": true }));
    let cases = [
        background("npm run dev", "serve the app"),
        background("cargo build", "build it"),
        background("echo a very long command that certainly goes well past the sixty characters a label may hold", ""),
        tool_call("Bash", json!({ "command": "ls", "description": "foreground" })),
        tool_call("Read", json!({ "file_path": "a" })),
    ];
    check_cases(CHECK, |_| {}, &cases);
    let owned = compare(CHECK, |side| side.write("repo/turn.jsonl", TURN), |side| {
        let mut payload = tool_call("Monitor", json!({ "command": "tail -f x" }));
        payload["session_id"] = json!("parity");
        payload["transcript_path"] = json!(format!("{}/turn.jsonl", side.repo));
        payload
    });
    owned.assert_passes();
    assert!(owned.javascript.stdout.contains("[Opus 5.5]"), "{}", owned.javascript.stdout);
    let relabelled = compare(CHECK, |side| side.write("repo/turn.jsonl", TURN), |side| {
        let mut payload = background("npm run dev", "[sonnet 4] build it");
        payload["transcript_path"] = json!(format!("{}/turn.jsonl", side.repo));
        payload
    });
    relabelled.assert_passes();
    assert!(relabelled.javascript.stdout.contains("[Opus 5.5] build it"), "{}", relabelled.javascript.stdout);
}

#[test]
fn the_ready_shell_calls_agree() {
    check_shell_hook(CHECK);
}

/// The input the tool runs with when both hooks that change a command have answered, in the wiring's order.
fn merged_input(input: Value) -> (Value, Vec<bool>) {
    let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": "a1", "tool_name": "Bash", "tool_input": input });
    let kit = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let rows: Vec<Row> = [hook_broker_agent_tag::CHECK, CHECK]
        .into_iter()
        .map(|check: &dyn Check| {
            let call = TestCall::new(payload.clone()).kit_root(kit).build();
            let outcome = outcome_of(check, judged(check, &call), &call, &|_| Vec::new());
            Row { hook: check.name().to_string(), rider: false, outcome }
        })
        .collect();
    let changed = rows.iter().map(|row| row.outcome.stdout.contains("updatedInput")).collect();
    let out = merge(Event::PreToolUse, &rows, input.as_object().expect("an input"));
    // No document at all is a call left as it was sent.
    let document: Value = serde_json::from_str(&out.stdout).unwrap_or_default();
    (document["hookSpecificOutput"]["updatedInput"].clone(), changed)
}

#[test]
fn both_changes_to_one_call_reach_the_tool() {
    let (input, changed) = merged_input(json!({ "command": "node scripts/broker/wait.mjs j-1-2", "description": "wait", "run_in_background": true }));
    assert_eq!(changed, [true, true]);
    assert_eq!(input["command"], "node scripts/broker/wait.mjs --agent a1 --timeout 170 --tool-timeout 180 j-1-2");
    assert_eq!(input["timeout"], 180000);
    assert!(input["description"].as_str().is_some_and(|d| d.ends_with("] wait")), "{input}");
}

/// A `builds` call beside a broker wait: both change the command, and the later one, row-tag's, stands. As the JavaScript.
#[test]
fn a_builds_call_beside_a_wait_keeps_row_tags_command() {
    let command = "builds --wait a.rs; node wait.mjs j-1-2";
    let (input, changed) = merged_input(json!({ "command": command, "description": "both", "run_in_background": true }));
    assert_eq!(changed, [true, true]);
    assert_eq!(input["command"], format!("export CLAUDE_KIT_BUILD_WRITER='s|a1'; {command}"));
}

/// `kit builds` gets the prefix `builds` gets, and runs as it was sent.
#[test]
fn a_builds_call_through_the_kits_program_is_named_and_kept_as_written() {
    let command = "kit builds --wait a.rs";
    let (input, _) = merged_input(json!({ "command": command, "description": "wait", "run_in_background": true }));
    assert_eq!(input["command"], format!("export CLAUDE_KIT_BUILD_WRITER='s|a1'; {command}"));
}

/// Under auto mode the changed input is sent again by the agent, so a second pass must change nothing.
#[test]
fn the_changed_input_sent_again_is_left_alone() {
    let (first, _) = merged_input(json!({ "command": "cargo build", "description": "build", "run_in_background": true }));
    let (again, _) = merged_input(first.clone());
    assert!(again.is_null() || again == first, "{again}");
}

#[test]
fn a_foreground_call_starts_nothing() {
    let repo = TempDir::new("row");
    let call = json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "cargo check" } });
    TestCall::new(call).cwd(&repo.path("")).assert_within(CHECK, CHECK.budget()).expect("judged");
}
