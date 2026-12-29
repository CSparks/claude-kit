//! A subagent's report names every kit hook block its run hit (hooks/lib/blocks-hit.mjs). Every function takes a
//! transcript path or a text and fails open: an unreadable transcript holds nothing.

use std::sync::LazyLock;

use kit_base::{jstext, Env};
use kit_store::transcript::agent_scan::{agent_scan, shared_scan};
use regex::Regex;

/// The report rule, as the subagent guide prints it.
pub const BLOCKS_HIT_RULE: &str = "Your report's last line is exactly `Blocks hit: none`, or `Blocks hit: <check id> (<process failure | kit bug | known kit bug | gate too strict>): <what you did instead>`, one item per kit hook block, `;` between. A read-only agent never runs cap: the coordinator tickets it.";

const LINE_SHOWN_UNITS: usize = 160;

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

/// Each kit hook refusal in the agent's transcript, oldest first.
pub fn kit_blocks(transcript: &str, env: &Env) -> Vec<Block> {
    let Some(scan) = shared_scan(env, transcript) else { return Vec::new() };
    scan.refusals
        .iter()
        .map(|text| {
            let line = text.split('\n').find(|line| BLOCKED.is_match(line)).or_else(|| text.split('\n').next()).unwrap_or("");
            let units: Vec<u16> = jstext::trim(line).encode_utf16().take(LINE_SHOWN_UNITS).collect();
            Block { check: check_id_of(text, "unnamed"), line: String::from_utf16_lossy(&units) }
        })
        .collect()
}

/// The last SubagentHandback message, else the last assistant text.
pub fn agent_report(transcript: &str) -> String {
    agent_scan(transcript).map(|scan| scan.report.clone()).unwrap_or_default()
}

/// Every hand-back message and the last text, oldest first: a refused duplicate is still the agent's report.
pub fn agent_reports(transcript: &str) -> Vec<String> {
    let Some(scan) = agent_scan(transcript) else { return Vec::new() };
    scan.handbacks.iter().chain(&scan.last_text).cloned().collect()
}

/// The stop ends a turn that only waits: the hand-back contract stands, no hand-back yet, and a background shell the
/// agent started has no finish notice.
pub fn waiting_turn(transcript: &str, env: &Env) -> bool {
    let Some(scan) = shared_scan(env, transcript) else { return false };
    let unnoticed = |id: &String| {
        let tag = format!("<task-id>{id}</task-id>");
        !scan.notices.iter().any(|notice| notice.contains(&tag))
    };
    scan.is_contracted && scan.handbacks.is_empty() && scan.shells.by_task.keys().any(unnoticed)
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
