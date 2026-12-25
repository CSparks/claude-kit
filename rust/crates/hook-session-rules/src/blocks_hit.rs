//! A subagent's report names every kit hook block its run hit (hooks/lib/blocks-hit.mjs). Every function takes a
//! transcript path or a text and fails open: an unreadable transcript holds nothing.

use std::sync::LazyLock;

use kit_base::jstext;
use kit_store::questions::orphan_shells::shell_commands;
use regex::Regex;
use serde_json::Value;

/// The report rule, as the subagent guide prints it.
pub const BLOCKS_HIT_RULE: &str = "Your report's last line is exactly `Blocks hit: none`, or `Blocks hit: <check id> (<process failure | kit bug | known kit bug | gate too strict>): <what you did instead>`, one item per kit hook block, `;` between. A read-only agent never runs cap: the coordinator tickets it.";

const HANDBACK_TOOL: &str = "SubagentHandback";
const FINISH_NOTICE: &str = "<task-notification>";
const LINE_SHOWN_UNITS: usize = 160;

static HOOK_REFUSAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u:\b)hook error(?-u:\b)").expect("a fixed pattern"));
static BLOCK_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u:\b)BLOCK(?:ED| TRIAGE)(?-u:\b)").expect("a fixed pattern"));
static BLOCKED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u:\b)BLOCKED(?-u:\b)").expect("a fixed pattern"));
static CHECK_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(id: ([A-Za-z0-9_-]+)\)|check-id:? ([A-Za-z0-9_-]+)").expect("a fixed pattern"));
static TOO_STRICT: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i-u)too strict").expect("a fixed pattern"));
/// JavaScript's `^` also starts a line after `\r`, U+2028 and U+2029, and its `\s` is not Rust's.
static BLOCKS_LINE: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(r"(?m)(?:^|[\r\x{{2028}}\x{{2029}}])[{SPACE}>*_\-•]*(?:[0-9]+[.)][{SPACE}]*)?[*_]*(?i-u:Blocks hit)[*_]*[{SPACE}]*:", SPACE = crate::JS_SPACE);
    Regex::new(&pattern).expect("a fixed pattern")
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub check: String,
    pub line: String,
}

/// The rows whose line holds `word`, every row for "".
fn rows_with(word: &str, transcript: &str) -> Vec<Value> {
    let Ok(bytes) = std::fs::read(transcript) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    text.split('\n').filter(|line| line.contains(word)).filter_map(|line| kit_base::jsjson::parse(line).ok()).collect()
}

fn rows(transcript: &str) -> Vec<Value> {
    rows_with("", transcript)
}

fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn content_of(row: &Value) -> &[Value] {
    row.pointer("/message/content").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn of_type<'a>(rows: &'a [Value], kind: &'a str) -> impl Iterator<Item = &'a Value> {
    rows.iter().filter(move |row| text_of(row, "type") == kind)
}

fn result_text(block: &Value) -> String {
    match block.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts.iter().map(|part| text_of(part, "text")).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

fn is_handback(block: &Value) -> bool {
    text_of(block, "type") == "tool_use" && text_of(block, "name") == HANDBACK_TOOL
}

fn handback_message(block: &Value) -> String {
    block.pointer("/input/message").and_then(Value::as_str).unwrap_or("").to_string()
}

fn spoken(block: &Value) -> Option<&str> {
    let text = text_of(block, "text");
    (text_of(block, "type") == "text" && !jstext::trim(text).is_empty()).then_some(text)
}

/// Each kit hook refusal in the agent's transcript, oldest first.
pub fn kit_blocks(transcript: &str) -> Vec<Block> {
    rows_with("hook error", transcript)
        .iter()
        .flat_map(content_of)
        .filter(|block| text_of(block, "type") == "tool_result")
        .map(result_text)
        .filter(|text| HOOK_REFUSAL.is_match(text) && BLOCK_WORD.is_match(text))
        .map(|text| {
            let line = text.split('\n').find(|line| BLOCKED.is_match(line)).or_else(|| text.split('\n').next()).unwrap_or("");
            let units: Vec<u16> = jstext::trim(line).encode_utf16().take(LINE_SHOWN_UNITS).collect();
            Block { check: check_id_of(&text, "unnamed"), line: String::from_utf16_lossy(&units) }
        })
        .collect()
}

/// The last SubagentHandback message, else the last assistant text.
pub fn agent_report(transcript: &str) -> String {
    let all = rows(transcript);
    let mut report = String::new();
    for block in of_type(&all, "assistant").flat_map(content_of) {
        if is_handback(block) {
            report = handback_message(block);
        } else if let Some(text) = spoken(block) {
            report = text.to_string();
        }
    }
    report
}

/// Every hand-back message and the last text, oldest first: a refused duplicate is still the agent's report.
pub fn agent_reports(transcript: &str) -> Vec<String> {
    let all = rows(transcript);
    let mut reports = Vec::new();
    let mut last_text = None;
    for block in of_type(&all, "assistant").flat_map(content_of) {
        if is_handback(block) {
            reports.push(handback_message(block));
        } else if let Some(text) = spoken(block) {
            last_text = Some(text.to_string());
        }
    }
    reports.extend(last_text);
    reports
}

fn user_text(row: &Value) -> String {
    match row.pointer("/message/content").and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => content_of(row).iter().map(|block| text_of(block, "text")).collect::<Vec<_>>().join("\n"),
    }
}

/// The stop ends a turn that only waits: the hand-back contract stands, no hand-back yet, and a background shell the
/// agent started has no finish notice.
pub fn waiting_turn(transcript: &str) -> bool {
    let all = rows(transcript);
    if !of_type(&all, "user").any(|row| user_text(row).contains(HANDBACK_TOOL)) || of_type(&all, "assistant").flat_map(content_of).any(is_handback) {
        return false;
    }
    let notices = of_type(&all, "user").map(user_text).filter(|text| text.contains(FINISH_NOTICE)).collect::<Vec<_>>().join("\n");
    shell_commands(transcript).keys().any(|id| !notices.contains(&format!("<task-id>{id}</task-id>")))
}

/// The report carries a `Blocks hit:` line.
pub fn names_blocks(report: &str) -> bool {
    BLOCKS_LINE.is_match(report)
}

/// The check id a hook refusal names, or `fallback`.
pub fn check_id_of(text: &str, fallback: &str) -> String {
    CHECK_ID.captures(text).and_then(|found| found.get(1).or_else(|| found.get(2))).map_or(fallback, |id| id.as_str()).to_string()
}

/// Of `checks`, those the report's `Blocks hit:` text calls a too-strict gate.
pub fn strict_checks(report: &str, checks: &[String]) -> Vec<String> {
    let Some(at) = BLOCKS_LINE.find(report).map(|found| found.start()) else { return Vec::new() };
    let items: Vec<&str> = report[at..].split([';', '\n']).filter(|item| TOO_STRICT.is_match(item)).collect();
    let mut strict: Vec<String> = Vec::new();
    for check in checks {
        if !strict.contains(check) && items.iter().any(|item| item.contains(check.as_str())) {
            strict.push(check.clone());
        }
    }
    strict
}

#[cfg(test)]
mod tests;
