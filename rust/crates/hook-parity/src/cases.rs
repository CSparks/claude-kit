//! A port's own cases: the fields of each event, compared in fresh fixtures.

use hook_core::Check;
use serde_json::{json, Value};

use crate::compare::{compare, compare_listed, Report};
use crate::side::Side;

/// The fields of a `PreToolUse` event for `tool` with `input`.
pub fn tool_call(tool: &str, input: Value) -> Value {
    json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input })
}

/// `fields` as a payload of the fixture's session and repo; a field named in `fields` wins.
pub(crate) fn payload_of(side: &Side, fields: &Value) -> Value {
    let mut payload = json!({ "session_id": "parity", "cwd": side.repo });
    if let (Some(payload), Some(fields)) = (payload.as_object_mut(), fields.as_object()) {
        payload.extend(fields.clone());
    }
    payload
}

/// Compares each case, and each difference listed for the hook, in a fixture of its own that `seed` prepared. Panics
/// with every case that fails, else gives the cases' reports in order.
pub fn check_cases(check: &dyn Check, seed: impl Fn(&Side), cases: &[Value]) -> Vec<Report> {
    let reports: Vec<Report> = cases.iter().map(|fields| compare(check, &seed, |side| payload_of(side, fields))).collect();
    let listed = compare_listed(check, &seed);
    let failed: Vec<String> = cases
        .iter()
        .map(Value::to_string)
        .zip(&reports)
        .filter_map(|(case, report)| report.verdict.as_ref().err().map(|why| format!("{case}: {why}")))
        .chain(listed.iter().filter_map(|report| report.verdict.clone().err()))
        .collect();
    assert!(failed.is_empty(), "{} failing case(s):\n{}", failed.len(), failed.join("\n"));
    reports
}
