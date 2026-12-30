//! The kept summary of a questionnaire draft that passed `q gates question --draft` (hooks/lib/summary-drafts.mjs). The
//! dry run records it; a hook reads it to show it above the dialog.

use kit_base::jspath::{self, Style};
use kit_base::private_dir::{private_dir, read_private, write_replacing};
use kit_base::{jstext, Env};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::js;

pub const SUMMARY_TTL_MS: i64 = 60 * 60 * 1000;
const FOLDER: &str = "question-summaries";
const OPENING_WORDS: usize = 10;
pub const SUMMARY_PREFIX: &str = "Summary of the question below (Claude's dry-run draft):\n\n";

fn norm(text: &str) -> String {
    jstext::trim(&js::collapse_space(&text.to_lowercase())).to_string()
}

fn norm_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => norm(s),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(other) => norm(&other.to_string()),
    }
}

/// The fingerprint of a questionnaire: every question line and option label, in order.
pub fn questions_key(questions: &Value) -> String {
    let lines = questions.as_array().map(Vec::as_slice).unwrap_or_default().iter().map(|q| {
        let options = q.get("options").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let mut parts = vec![norm_value(q.get("question"))];
        parts.extend(options.iter().map(|o| norm_value(o.get("label"))));
        parts.join("|")
    });
    lines.collect::<Vec<_>>().join("||")
}

/// `<sha256 of the key>.json`, the name the JavaScript writer gives the entry.
fn entry_name(questions: &Value) -> String {
    let digest = Sha256::digest(questions_key(questions).as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{hex}.json")
}

/// An entry still within the TTL.
fn live_entry(file: &str, now_ms: i64) -> Option<Value> {
    let entry = serde_json::from_str::<Value>(&read_private(file)).ok()?;
    let at = entry.get("at").and_then(Value::as_f64).unwrap_or(0.0);
    (now_ms as f64 - at < SUMMARY_TTL_MS as f64).then_some(entry)
}

/// The kept summary for this questionnaire within the TTL, "" when none.
pub fn draft_summary(questions: &Value, now_ms: i64, env: &Env) -> String {
    let dir = private_dir(FOLDER, env);
    if dir.is_empty() {
        return String::new();
    }
    let entry = live_entry(&jspath::join(Style::native(), &[&dir, &entry_name(questions)]), now_ms);
    entry.and_then(|entry| Some(entry.get("summary")?.as_str()?.to_string())).unwrap_or_default()
}

fn is_entry_name(name: &str) -> bool {
    name.strip_suffix(".json").is_some_and(|hex| hex.len() == Sha256::output_size() * 2 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// Keeps the summary for that questionnaire and removes the entries past the TTL; false when no safe folder exists.
pub fn record_summary(questions: &Value, summary: &str, now_ms: i64, env: &Env) -> bool {
    let dir = private_dir(FOLDER, env);
    if dir.is_empty() {
        return false;
    }
    let names = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned());
    for name in names.filter(|name| is_entry_name(name)) {
        let file = jspath::join(Style::native(), &[&dir, &name]);
        if live_entry(&file, now_ms).is_none() {
            let _ = std::fs::remove_file(&file);
        }
    }
    write_replacing(&dir, &entry_name(questions), &jstext::to_json(&json!({ "at": now_ms, "summary": jstext::trim(summary) })))
}

/// Whether a private folder exists to keep summaries in; without one none is demanded.
pub fn summary_store_available(env: &Env) -> bool {
    !private_dir(FOLDER, env).is_empty()
}

/// `text.split(/\s+/)`: a leading or trailing run of space leaves an empty part.
fn split_space(text: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = js::words_of(text).collect();
    if text.starts_with(jstext::is_space) {
        parts.insert(0, "");
    }
    if text.ends_with(jstext::is_space) && !jstext::trim(text).is_empty() || parts.is_empty() {
        parts.push("");
    }
    parts
}

/// True when a text block of the turn already carries the summary's opening words.
pub fn summary_shown_as_text(summary: &str, blocks: &[Value]) -> bool {
    let opening = norm(&split_space(summary).into_iter().take(OPENING_WORDS).collect::<Vec<_>>().join(" "));
    !opening.is_empty()
        && blocks.iter().any(|b| b.get("kind").and_then(Value::as_str) == Some("text") && norm_value(b.get("text")).contains(&opening))
}

/// The text the maintainer sees above the dialog.
pub fn summary_message(summary: &str) -> String {
    format!("{SUMMARY_PREFIX}{summary}")
}

/// The line that tells the session the summary was shown.
pub fn shown_note(summary: &str) -> String {
    format!("The kept dry-run summary ({} words) was shown to Chris above the dialog as a hook message.", js::words_of(summary).count())
}
