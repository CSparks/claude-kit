//! What the tests of the Stop hooks share: transcript rows, the comparison with the JavaScript on one transcript and
//! the cost of an ordinary stop.

#![allow(dead_code)]

use hook_core::testing::TestCall;
use hook_core::Check;
use hook_parity::{compare, Report, Side};
use serde_json::{json, Value};

pub fn user(text: &str) -> Value {
    json!({ "type": "user", "timestamp": "2026-06-15T09:00:00.000Z", "message": { "content": text } })
}

pub fn assistant(text: &str) -> Value {
    json!({ "type": "assistant", "timestamp": "2026-06-15T09:00:01.000Z", "message": { "content": [{ "type": "text", "text": text }] } })
}

pub fn tool(id: &str, name: &str, input: Value) -> Value {
    json!({ "type": "assistant", "timestamp": "2026-06-15T09:00:02.000Z", "message": { "content": [{ "type": "tool_use", "id": id, "name": name, "input": input }] } })
}

pub fn jsonl(rows: &[Value]) -> String {
    rows.iter().map(|row| format!("{row}\n")).collect()
}

fn stop(side: &Side, extra: &Value) -> Value {
    let mut payload = json!({ "hook_event_name": "Stop", "session_id": "parity", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) });
    if let (Some(payload), Some(extra)) = (payload.as_object_mut(), extra.as_object()) {
        payload.extend(extra.clone());
    }
    payload
}

/// Runs both hooks on a `Stop` with this transcript in a fixture `seed` prepared, and fails on any difference.
pub fn agree_in(check: &dyn Check, rows: &[Value], extra: Value, seed: impl Fn(&Side)) -> Report {
    let report = compare(
        check,
        |side| {
            side.write("t.jsonl", &jsonl(rows));
            seed(side);
        },
        |side| stop(side, &extra),
    );
    // Where the once-only record of a block is kept is the one listed difference: the JavaScript writes it in the temp
    // folder, `kit_store::frameworks::block_once` in the private state folder. Outputs are compared before files, so a
    // first difference there means the outputs agree.
    if let Err(why) = &report.verdict {
        assert!(why.contains("differs: state/block-once/"), "{why}");
    }
    report
}

pub fn agree(check: &dyn Check, rows: &[Value]) -> Report {
    agree_in(check, rows, json!({}), |_| {})
}

/// The hook's budget on a turn it has nothing to say about, in an adopted repo, a transcript of 2,000 rows behind it.
pub fn costs_little(check: &dyn Check) {
    let side = Side::new("cost");
    let mut rows = vec![user("go"), assistant("The counter now starts at zero.")];
    rows.extend((0..2_000).map(|i| tool(&format!("t{i}"), "Read", json!({ "file_path": "a.rs" }))));
    rows.push(assistant("Done."));
    side.write("t.jsonl", &jsonl(&rows));
    let mut call = TestCall::new(stop(&side, &json!({}))).cwd(&side.repo);
    for (name, value) in side.env.iter() {
        call = call.env(name, value);
    }
    call.assert_within(check, check.budget()).expect("an ordinary stop");
}
