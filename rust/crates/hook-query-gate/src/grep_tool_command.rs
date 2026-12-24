//! The Grep tool judged as the `rg` it is (hooks/lib/grep-tool-command.mjs): its input rendered as one command line in
//! which every field is one token plain quote pairing reads back whole.

use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;
use serde_json::{Map, Value};

use crate::text::pattern;

static SAFE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9A-Za-z_@%+=:,./\\-]+$"));

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String(value)`.
fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => jstext::number_text(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| if item.is_null() { String::new() } else { js_string(item) })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

fn single(text: &str) -> String {
    format!("'{text}'")
}

fn bare(value: &Value) -> String {
    let text = js_string(value);
    if SAFE.is_match(&text) {
        text
    } else if text.contains('\'') {
        format!("\"{text}\"")
    } else {
        single(&text)
    }
}

/// `rg [-t T] [--glob G] [-i] <pattern> [<path>]`.
pub fn grep_tool_command(input: &Map<String, Value>) -> String {
    let given = |key: &str| input.get(key).filter(|v| truthy(v));
    let mut parts = vec!["rg".to_string()];
    if let Some(kind) = given("type") {
        parts.extend(["-t".to_string(), bare(kind)]);
    }
    if let Some(glob) = given("glob") {
        parts.extend(["--glob".to_string(), single(&js_string(glob).replace('\'', "?"))]);
    }
    if given("-i").is_some() {
        parts.push("-i".to_string());
    }
    let searched = input.get("pattern").filter(|v| !v.is_null()).map(js_string).unwrap_or_default();
    parts.push(single(&searched.replace('\'', "\\x27")));
    if let Some(path) = given("path") {
        parts.push(bare(path));
    }
    parts.join(" ")
}
