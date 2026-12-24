//! Three hooks compared end to end, and the tool's own check that it sees a difference.

mod checks;

use hook_parity::{compare, Outcome, Report, Side};
use serde_json::{json, Value};

fn agrees(report: &Report) {
    if let Some(difference) = &report.first_difference {
        println!("first difference: {difference}");
    }
    assert_eq!(report.first_difference, None, "{report:#?}");
}

fn adopted(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
}

fn knowledge(side: &Side) {
    adopted(side);
    side.write("plugin/research/README.md", "| Doc | Topic |\n|---|---|\n| [Bevy](lib-bevy.md) | engine |\n");
}

fn prompt(side: &Side, text: &str) -> Value {
    json!({ "hook_event_name": "UserPromptSubmit", "session_id": "parity", "cwd": side.repo, "prompt": text })
}

fn workflow(side: &Side, script: &str) -> Value {
    json!({ "hook_event_name": "PreToolUse", "session_id": "parity", "cwd": side.repo, "tool_name": "Workflow", "tool_input": { "script": script } })
}

#[test]
fn a_refusal_is_the_same_both_ways() {
    let script = "const a = 1;\nawait agent(a, { effort: 1 });\nawait agent(a, { model: 'sonnet', label: 'x' });";
    let report = compare("workflow-gate.mjs", adopted, |s| workflow(s, script), checks::workflow_gate);
    agrees(&report);
    assert_eq!(report.javascript.status, 2);
    assert!(!report.launcher_only.is_empty(), "the launcher records the refusal");
    println!("launcher-only files: {:?}", report.launcher_only);
}

#[test]
fn added_text_is_the_same_both_ways() {
    let ask = format!("Please redesign the whole thing from scratch. {}", "detail ".repeat(30));
    let report = compare("big-ask-nudge.mjs", adopted, |s| prompt(s, &ask), checks::big_ask_nudge);
    agrees(&report);
    assert!(report.javascript.stderr.contains("big ask detected"));
}

#[test]
fn a_pass_is_the_same_both_ways() {
    let report = compare("big-ask-nudge.mjs", adopted, |s| prompt(s, "a small thing"), checks::big_ask_nudge);
    agrees(&report);
    assert_eq!(report.javascript, Outcome::default());
}

#[test]
fn a_written_file_is_compared() {
    let call = |side: &Side| {
        json!({ "hook_event_name": "PostToolUse", "session_id": "parity", "cwd": side.repo, "tool_name": "mcp__x__context7__query-docs",
            "tool_input": { "libraryId": "/bevy/bevy", "query": " systems " } })
    };
    let report = compare("context7-ledger.mjs", knowledge, call, checks::context7_ledger);
    agrees(&report);
    assert!(report.javascript.stderr.contains("research/lib-bevy.md"));
}

#[test]
fn a_difference_in_text_or_file_is_reported() {
    let ask = format!("Please overhaul it. {}", "detail ".repeat(30));
    let wrong = |payload: &Value, side: &Side| {
        let right = checks::big_ask_nudge(payload, side);
        Outcome { stderr: right.stderr.replace("one-shot", "two-shot"), ..right }
    };
    let report = compare("big-ask-nudge.mjs", adopted, |s| prompt(s, &ask), wrong);
    let found = report.first_difference.expect("a difference");
    assert!(found.starts_with("stderr line 1:") && found.contains("two-shot"), "{found}");

    let extra = |_: &Value, side: &Side| {
        side.write("repo/left-behind.txt", "x");
        Outcome::default()
    };
    let report = compare("big-ask-nudge.mjs", adopted, |s| prompt(s, "small"), extra);
    let found = report.first_difference.expect("a difference");
    assert!(found.starts_with("repo/left-behind.txt line 1:"), "{found}");
}
