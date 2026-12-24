//! What a dispatch is judged by: context, claims, jobs, rulings and the text of a turn.

pub mod agent_context;
pub mod code_index_extract;
pub mod context_breakdown;
pub mod dispatch_broker;
pub mod dispatch_context;
pub mod dispatch_job;
pub mod dispatch_outcomes;
pub mod framework_scope;
pub mod gate_jobs;
pub mod harness_frames;
pub mod inbox_rulings;
pub mod limits;
pub mod live_claims;
pub mod question_checks;
pub mod ruling_messages;
pub mod superseded_decisions;
pub mod ticket_store;
pub mod turn_text;
pub mod waste_cache;

#[cfg(test)]
mod compare;
#[cfg(test)]
mod compare_store;

use kit_base::jstext;
use serde_json::{Map, Value};

/// A roster row, with every key of its JSON line.
pub type Row = Map<String, Value>;

/// The characters JavaScript's `\s` matches, for use inside a character class.
pub(crate) const JS_SPACE: &str = r"\t\n\x0B\x0C\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";

/// `text.slice(start, end)` in UTF-16 units, for non-negative bounds.
pub(crate) fn slice16(text: &str, start: usize, end: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().skip(start).take(end.saturating_sub(start)).collect();
    String::from_utf16_lossy(&units)
}

pub(crate) fn len16(text: &str) -> usize {
    text.encode_utf16().count()
}

/// JavaScript truthiness; a missing value is `undefined`.
pub(crate) fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `String(value)`.
pub(crate) fn js_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => jstext::number_text(n.as_f64().unwrap_or(f64::NAN)),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        Value::Array(items) => items.iter().map(|v| if v.is_null() { String::new() } else { js_string(v) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// `String(value || '')`.
pub(crate) fn string_or_empty(value: Option<&Value>) -> String {
    value.filter(|v| truthy(Some(v))).map(js_string).unwrap_or_default()
}
