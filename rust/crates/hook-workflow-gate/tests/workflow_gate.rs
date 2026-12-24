//! The Workflow cases of hooks/panel-rows.test.mjs.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Answer;
use hook_workflow_gate::workflow_lint::{has_escape, lint_workflow_script};
use hook_workflow_gate::CHECK;
use serde_json::{json, Value};

const BAD: &str = "export const meta = { name: 'x', description: 'y' }\nconst a = await agent('find it')\nconst b = await agent('judge it', { model: 'opus' })\n";
const GOOD: &str = "export const meta = { name: 'x', description: 'y' }\nconst a = await agent('say agent(x) in a prompt', { model: 'sonnet', label: '[Sonnet 5.5] find' })\n// agent('commented out')\n";

fn run(input: Value, cwd: &str) -> Answer {
    TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Workflow", "tool_input": input }))
        .cwd(cwd)
        .run(CHECK)
        .expect("the check runs")
}

#[test]
fn a_missing_model_and_a_missing_label_are_both_named() {
    let problems = lint_workflow_script(BAD);
    assert_eq!(problems.len(), 2);
    assert!(problems[0].problem.contains("model"));
}

#[test]
fn labelled_calls_pass_and_a_string_or_comment_holds_no_call() {
    assert_eq!(lint_workflow_script(GOOD), []);
    assert_eq!(lint_workflow_script("agent(p, { model: 'opus', label: `[Opus 5.5] ${i}` })"), []);
}

#[test]
fn spread_options_are_flagged() {
    assert_eq!(lint_workflow_script("agent(p, { ...opts })").len(), 1);
}

#[test]
fn an_unlabelled_script_is_refused_naming_the_lines() {
    let refusal = run(json!({ "script": BAD }), "/repo").refusal.expect("a refusal");
    assert!(refusal.starts_with("BLOCKED: Workflow script has unlabelled agent() calls (KIT-T461)."));
    assert!(refusal.contains("  line 2: ") && refusal.contains("  line 3: ") && refusal.contains("BLOCK TRIAGE"), "{refusal}");
    assert!(!refusal.contains("more\n"));
}

#[test]
fn only_eight_problems_are_shown() {
    let refusal = run(json!({ "script": "agent(a)\n".repeat(11) }), "/repo").refusal.expect("a refusal");
    assert!(refusal.contains("  line 8: ") && !refusal.contains("  line 9: ") && refusal.contains("\n  ... and 3 more\n"), "{refusal}");
}

#[test]
fn a_labelled_script_and_the_escape_token_pass_silently() {
    assert_eq!(run(json!({ "script": GOOD }), "/repo"), Answer::pass());
    let escaped = format!("// [allow-unlabelled-workflow: probe]\n{BAD}");
    assert_eq!(run(json!({ "script": escaped }), "/repo"), Answer::pass());
    assert!(has_escape("[ALLOW-UNLABELLED-WORKFLOW:\u{a0}why]"));
    assert!(!has_escape("[allow-unlabelled-workflow: ]") && !has_escape("[allow-unlabelled-workflow:\u{feff}]"));
    assert_eq!(run(json!({ "script": "" }), "/repo"), Answer::pass());
}

#[test]
fn a_script_file_is_linted_and_an_unreadable_one_passes() {
    let dir = TempDir::new("workflow-gate");
    dir.write("wf.js", BAD);
    let cwd = dir.path("");
    assert!(run(json!({ "scriptPath": dir.path("wf.js") }), &cwd).is_refusal());
    assert!(run(json!({ "scriptPath": "wf.js" }), &cwd).is_refusal());
    assert_eq!(run(json!({ "scriptPath": "gone.js" }), &cwd), Answer::pass());
    assert_eq!(run(json!({ "scriptPath": "" }), &cwd), Answer::pass());
}

#[test]
fn templates_nested_past_reading_are_refused_and_break_nothing() {
    let deep = "`${".repeat(100_000);
    assert!(!lint_workflow_script(&deep).is_empty());
}

#[test]
fn a_run_by_name_passes_with_a_notice() {
    let answer = run(json!({ "name": "saved" }), "/repo");
    assert!(!answer.is_refusal() && answer.notes.contains("not linted"));
}
