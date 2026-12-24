//! The text side of `hooks/lib/tool-writes.mjs`: content hashes, line endings and what an Edit or Write leaves.

use serde_json::Value;
use sha1::{Digest, Sha1};

pub fn hash_of(data: &[u8]) -> String {
    Sha1::digest(data).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn to_lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

pub(crate) fn to_crlf(text: &str) -> String {
    to_lf(text).replace('\n', "\r\n")
}

/// The text an Edit leaves; `None` when `old_string` is absent.
fn edited_text(current: &str, old: &str, tool_input: &Value) -> Option<String> {
    let old = to_lf(old);
    let new = match tool_input.get("new_string") {
        None | Some(Value::Null) => String::new(),
        Some(value) => to_lf(value.as_str()?),
    };
    let lf = to_lf(current);
    let at = lf.find(&old)?;
    let all = match tool_input.get("replace_all") {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(_) => true,
    };
    Some(if !all {
        format!("{}{new}{}", &lf[..at], &lf[at + old.len()..])
    } else if old.is_empty() {
        lf.chars().map(String::from).collect::<Vec<_>>().join(&new)
    } else {
        lf.replace(&old, &new)
    })
}

/// Hashes of the content an Edit or Write leaves; empty when unknown.
pub fn predicted_hashes(current: Option<&str>, tool_input: &Value) -> Vec<String> {
    if let Some(content) = tool_input.get("content").and_then(Value::as_str) {
        return vec![hash_of(content.as_bytes())];
    }
    let (Some(old), Some(current)) = (tool_input.get("old_string").and_then(Value::as_str), current) else {
        return Vec::new();
    };
    let Some(edited) = edited_text(current, old, tool_input) else { return Vec::new() };
    let mut hashes = vec![hash_of(edited.as_bytes())];
    if current.contains("\r\n") {
        let crlf = hash_of(to_crlf(&edited).as_bytes());
        if !hashes.contains(&crlf) {
            hashes.push(crlf);
        }
    }
    hashes
}
