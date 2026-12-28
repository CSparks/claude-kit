//! The port compared by hook-parity: the ready shell calls, and a refusal, a pass, a missing field, another tool and a
//! repo without `.ai/`.
//!
//! The search log's file name holds the repo's path, which differs between the two fixtures, so each side logs into a
//! folder outside its fixture and the rows are compared here.

use std::fs;

use hook_core::testing::TempDir;
use hook_parity::{ready_cases, seeded_pair, tool_call, Pair, Side};
use hook_query_gate::JUDGE as CHECK;
use serde_json::{json, Value};

const LOG_DIR: &str = "CLAUDE_KIT_SEARCH_LOG_DIR";
/// The launcher's record of a refused call goes here, which is the service's work and no check's.
const STATE_DIR: &str = "CLAUDE_KIT_TURN_STATE";
const BEFORE: &str = "PreToolUse";

fn log_apart(pair: &mut Pair, temp: &TempDir) {
    for (side, name) in pair.sides.iter_mut().zip(["js", "rs"]) {
        side.env.set(LOG_DIR, &temp.path(name));
        side.env.set(STATE_DIR, &temp.path(&format!("state-{name}")));
    }
}

/// The rows one side logged, without their times.
fn logged(temp: &TempDir, side: &str) -> Vec<String> {
    let mut rows = Vec::new();
    for entry in fs::read_dir(temp.path(side)).into_iter().flatten().flatten() {
        for line in fs::read_to_string(entry.path()).expect("a log file").lines() {
            let mut row: serde_json::Map<String, Value> = serde_json::from_str(line).expect("a log row");
            assert!(row.shift_remove("ts").is_some(), "a row without its time");
            rows.push(Value::Object(row).to_string());
        }
    }
    rows
}

fn payload(side: &Side, fields: &Value) -> Value {
    let mut payload = json!({ "session_id": "parity", "cwd": side.repo });
    payload.as_object_mut().expect("an object").extend(fields.as_object().expect("fields").clone());
    payload
}

#[test]
fn the_ready_shell_calls_end_as_the_javascript_does() {
    let temp = TempDir::new("query-gate-parity-ready");
    let mut pair = seeded_pair();
    log_apart(&mut pair, &temp);
    let mut failed = Vec::new();
    for (i, case) in ready_cases().iter().enumerate() {
        let report = pair.compare(CHECK, |side| case.payload(i + 1, BEFORE, side));
        if case.refused_by.as_deref() == Some("query-gate.mjs") && report.javascript.status != 2 {
            failed.push(format!("{}: the JavaScript did not refuse it, so the fixture is wrong", case.name));
        }
        if let Err(why) = report.verdict {
            failed.push(format!("{}: {why}", case.name));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    let js = logged(&temp, "js");
    assert!(!js.is_empty(), "no call was logged, so no row was compared");
    assert_eq!(js, logged(&temp, "rs"));
}

#[test]
fn the_kinds_of_call_end_as_the_javascript_does() {
    let temp = TempDir::new("query-gate-parity-kinds");
    let cases = [
        tool_call("Bash", json!({ "command": "grep -rn PhysicsSim src/" })),
        tool_call("Bash", json!({ "command": "git status" })),
        tool_call("Bash", json!({})),
        tool_call("Write", json!({ "file_path": "a.rs", "content": "grep -rn x src/" })),
    ];
    let mut statuses = Vec::new();
    for fields in &cases {
        let mut pair = Pair::new(|_| {});
        log_apart(&mut pair, &temp);
        let report = pair.compare(CHECK, |side| payload(side, fields));
        report.assert_passes();
        statuses.push(report.javascript.status);
    }
    assert_eq!(statuses, [2, 0, 0, 0]);
    assert_eq!(logged(&temp, "js"), logged(&temp, "rs"));
}

#[test]
fn a_repo_without_the_work_store_is_left_alone() {
    let pair = Pair::new(|side| fs::remove_dir_all(format!("{}/.ai", side.repo)).expect("the store folder"));
    let fields = tool_call("Bash", json!({ "command": "grep -rn PhysicsSim src/" }));
    let report = pair.compare(CHECK, |side| payload(side, &fields));
    report.assert_passes();
    assert_eq!(report.javascript.status, 0);
}
