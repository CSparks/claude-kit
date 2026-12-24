//! The hook and its check end to end on the same payloads, texts and files compared.

use hook_parity::{compare, Report, Side};
use hook_workflow_gate::CHECK;
use serde_json::{json, Value};

const BAD: &str = "const a = await agent('find it')\nconst b = await agent('judge it', { model: 'opus' })\n";
const GOOD: &str = "await agent('x', { model: 'sonnet', label: '[Sonnet 5.5] find' })\n";

fn adopted(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
}

fn payload(side: &Side, tool: &str, input: Value) -> Value {
    json!({ "hook_event_name": "PreToolUse", "session_id": "parity", "cwd": side.repo, "tool_name": tool, "tool_input": input })
}

fn agrees(report: Report, status: i32) -> Report {
    assert_eq!(report.first_difference, None, "{report:#?}");
    assert_eq!(report.javascript.status, status, "{report:#?}");
    report
}

fn workflow(input: Value, status: i32) -> Report {
    agrees(compare(CHECK, adopted, |s| payload(s, "Workflow", input.clone())), status)
}

#[test]
fn an_inline_script() {
    workflow(json!({ "script": BAD }), 2);
    workflow(json!({ "script": GOOD }), 0);
    workflow(json!({ "script": format!("// [allow-unlabelled-workflow: probe]\n{BAD}") }), 0);
}

#[test]
fn a_script_file() {
    let seed = |s: &Side| {
        adopted(s);
        s.write("repo/wf.js", BAD);
    };
    agrees(compare(CHECK, seed, |s| payload(s, "Workflow", json!({ "scriptPath": "wf.js" }))), 2);
    workflow(json!({ "scriptPath": "gone.js" }), 0);
}

/// A deliberate difference: the file is linted too.
#[test]
fn a_script_file_beside_an_inline_script() {
    let seed = |s: &Side| {
        adopted(s);
        s.write("repo/wf.js", BAD);
    };
    let report = compare(CHECK, seed, |s| payload(s, "Workflow", json!({ "script": GOOD, "scriptPath": "wf.js" })));
    assert_eq!((report.javascript.status, report.rust.status), (0, 2), "{report:#?}");
}

#[test]
fn no_script_and_another_tool() {
    assert!(workflow(json!({ "name": "saved" }), 0).javascript.stderr.contains("not linted"));
    workflow(json!({ "script": 7 }), 0);
    agrees(compare(CHECK, adopted, |s| payload(s, "Bash", json!({ "command": "ls" }))), 0);
    agrees(compare(CHECK, adopted, |s| json!({ "hook_event_name": "PreToolUse", "cwd": s.repo })), 0);
}

#[test]
fn a_repo_without_a_store() {
    let seed = |s: &Side| std::fs::remove_dir_all(format!("{}/.ai", s.repo)).expect("the store goes");
    agrees(compare(CHECK, seed, |s| payload(s, "Workflow", json!({ "script": BAD }))), 2);
}

#[test]
fn a_session_that_has_seen_the_full_rule() {
    let seen = json!({ "type": "user", "message": "ticket the root cause and a prevention that stops the recurrence" });
    let seed = |s: &Side| {
        adopted(s);
        s.write("home/session.jsonl", &format!("{seen}\n"));
    };
    let report = agrees(
        compare(CHECK, seed, |s| {
            let mut event = payload(s, "Workflow", json!({ "script": BAD }));
            event["transcript_path"] = json!(format!("{}/home/session.jsonl", s.dir));
            event
        }),
        2,
    );
    assert!(report.javascript.stderr.contains("the full rule came with this session's first block"), "{report:#?}");
}
