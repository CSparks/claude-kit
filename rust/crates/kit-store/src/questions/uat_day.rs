//! A session never works more than one day without a UAT handoff (hooks/lib/uat-day.mjs). The handoff record is
//! `.ai/uat-handoffs.jsonl` of the project; the count of session work lives in machine-local turn state.

use std::fs;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::paths::{adopted, git_root};
use kit_base::{jstext, Env};
use serde_json::{json, Value};

use super::js;
use crate::frameworks::check_roots::outermost_root;
use crate::js::{date_parse, iso_string, pattern};
use crate::store_writes::append_as_verb;
use crate::turn_state::TurnStore;

pub const UAT_CHECK: &str = "uat-day";
pub const UAT_LIMIT_HOURS: f64 = 24.0;
pub const IDLE_GAP_HOURS: f64 = 3.0;
pub const UAT_WARN_HOURS: f64 = 4.0;
const MS_PER_HOUR: f64 = 3_600_000.0;
const SLOT: &str = "uat-day";
const OPEN_UNITS: usize = 400;
const DAY_UNITS: usize = 10;

pub const RECORD_USAGE: &str = "t uat --run \"<what he runs: the app or command>\" --do \"<what he does in it and what he should see>\"";
pub const ELSEWHERE_USAGE: &str = "t uat --elsewhere \"<his words saying he did UAT outside a Claude session>\"";

pub fn uat_log(root: &str) -> String {
    jspath::join(Style::native(), &[root, ".ai", "uat-handoffs.jsonl"])
}

/// The project whose handoffs and work count: the one the session started in (CLAUDE_PROJECT_DIR), else the outermost
/// superproject of `fallback`.
pub fn uat_root(fallback: &str, env: &Env) -> String {
    let session = env.non_empty("CLAUDE_PROJECT_DIR").map_or_else(String::new, |dir| git_root(dir, env));
    if adopted(&session) {
        return session;
    }
    let top = if fallback.is_empty() { String::new() } else { outermost_root(fallback, env) };
    if adopted(&top) {
        top
    } else {
        fallback.to_string()
    }
}

fn append(env: &Env, root: &str, record: &Value, now_ms: i64) -> Result<(), String> {
    let file = uat_log(root);
    let written = Path::new(&file)
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| append_as_verb(env, &file, &format!("{}\n", jstext::to_json(record)), now_ms));
    written.map_err(|why| format!("{file}: {why}"))
}

/// Records something he can run and what to do in it.
pub fn record_handoff(env: &Env, root: &str, run: &str, what: &str, now_ms: i64) -> Result<(), String> {
    let (run, what) = (jstext::trim(run), jstext::trim(what));
    if run.is_empty() || what.is_empty() {
        return Err(format!("a UAT handoff needs what he runs and what to do in it: {RECORD_USAGE}"));
    }
    if pattern!(r"(?i)^\s*(?:(?:the|a|an|my)\s+)?(?:\w+\s+){0,2}?(?:screenshots?|plans?|results?|pushe?s?|pushed|commits?|diffs?)\b|^\s*(?:cargo\s+(?:test|check)|tests?)\b").is_match(run) {
        return Err(format!("\"{run}\" is not a handoff: a screenshot, plan, test result or push is never one. Name the app or command he starts: {RECORD_USAGE}"));
    }
    append(env, root, &json!({ "at": iso_string(now_ms), "run": run, "do": what }), now_ms)
}

/// Records UAT he did outside a Claude session, in his words.
pub fn record_elsewhere(env: &Env, root: &str, words: &str, now_ms: i64) -> Result<(), String> {
    let said = jstext::trim(words);
    if said.is_empty() {
        return Err(format!("UAT done elsewhere is recorded with his words as the source: {ELSEWHERE_USAGE}"));
    }
    append(env, root, &json!({ "at": iso_string(now_ms), "said": said }), now_ms)
}

/// `{ at, run, do }` or `{ at, said }`, oldest first.
pub fn read_handoffs(root: &str) -> Vec<Value> {
    let Ok(bytes) = fs::read(uat_log(root)) else { return Vec::new() };
    String::from_utf8_lossy(&bytes).split('\n').filter_map(|line| serde_json::from_str(line).ok()).collect()
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

pub fn last_handoff(root: &str) -> Option<Value> {
    read_handoffs(root).pop().filter(truthy)
}

/// A template literal's rendering of a record field.
fn shown(value: Option<&Value>) -> String {
    match value {
        None => "undefined".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// The turn state counted since the same handoff as `last`.
fn aligned_state(turns: &TurnStore, root: &str, last: Option<&Value>) -> Option<Value> {
    let state = turns.read(root, SLOT).filter(truthy)?;
    let at = match last {
        Some(record) => record.get("at").cloned(),
        None => Some(Value::String(String::new())),
    };
    (state.get("handoffAt") == at.as_ref()).then_some(state)
}

fn number_of(state: &Value, key: &str) -> f64 {
    state.get(key).and_then(Value::as_f64).unwrap_or(f64::NAN)
}

/// Adds the work since the previous Stop; a gap of IDLE_GAP_HOURS or more is not work.
pub fn note_activity(turns: &TurnStore, root: &str, now_ms: i64) {
    let last = last_handoff(root);
    let mut state = aligned_state(turns, root, last.as_ref()).unwrap_or_else(|| {
        let at = last.as_ref().and_then(|record| record.get("at"));
        let beat = match &last {
            Some(_) => at.and_then(Value::as_str).and_then(|text| date_parse(text, 0)),
            None => Some(now_ms),
        };
        let handoff_at = if last.is_some() { at.cloned() } else { Some(json!("")) };
        let mut fresh = json!({ "handoffAt": handoff_at, "workMs": 0, "firstMs": now_ms, "lastBeatMs": beat });
        if handoff_at.is_none() {
            fresh.as_object_mut().map(|map| map.shift_remove("handoffAt"));
        }
        fresh
    });
    let gap = now_ms as f64 - number_of(&state, "lastBeatMs");
    let counted = if gap > 0.0 && gap < IDLE_GAP_HOURS * MS_PER_HOUR { gap } else { 0.0 };
    let work = number_of(&state, "workMs") + counted;
    if let Some(map) = state.as_object_mut() {
        let work = if work.is_finite() { json!(work as i64) } else { Value::Null };
        map.insert("workMs".to_string(), work);
        map.insert("lastBeatMs".to_string(), json!(now_ms));
    }
    turns.write(root, &state, SLOT);
}

#[derive(Clone, Debug)]
pub struct UatStatus {
    pub last: Option<Value>,
    pub work_ms: f64,
    pub hours: f64,
    pub over: bool,
    pub first_ms: f64,
}

/// None when there is no record and no counted work.
pub fn uat_status(turns: &TurnStore, root: &str, now_ms: i64) -> Option<UatStatus> {
    let last = last_handoff(root);
    let state = aligned_state(turns, root, last.as_ref());
    if last.is_none() && !state.as_ref().is_some_and(|s| number_of(s, "workMs") > 0.0) {
        return None;
    }
    let work_ms = state.as_ref().map_or(0.0, |s| number_of(s, "workMs"));
    let first_ms = state.as_ref().map_or(now_ms as f64, |s| number_of(s, "firstMs"));
    Some(UatStatus { last, work_ms, hours: work_ms / MS_PER_HOUR, over: work_ms > UAT_LIMIT_HOURS * MS_PER_HOUR, first_ms })
}

fn day(record: &Value) -> String {
    js::utf16_prefix(&shown(record.get("at")), DAY_UNITS)
}

fn hours_text(status: &UatStatus) -> String {
    format!("{} h", jstext::number_text((status.hours + 0.5).floor()))
}

fn source_text(last: &Value) -> String {
    match last.get("said").filter(|said| truthy(said)) {
        Some(said) => format!("done outside a Claude session, in his words \"{}\"", shown(Some(said))),
        None => shown(last.get("run")),
    }
}

fn last_text(status: &UatStatus) -> String {
    match &status.last {
        Some(last) => format!("last on record {}: {}", day(last), source_text(last)),
        None => "no UAT handoff on record in this store".to_string(),
    }
}

fn since_text(status: &UatStatus) -> String {
    let from = if status.last.is_some() { "the last UAT handoff on record in this store" } else { "the first counted work" };
    format!("{} of session work since {from} ({})", hours_text(status), last_text(status))
}

fn elsewhere_hint() -> String {
    format!("The record is all this store knows: if he did UAT outside a Claude session, record his words with {ELSEWHERE_USAGE}.")
}

/// The orient line, "" when there is nothing to say.
pub fn orient_line(turns: &TurnStore, root: &str, now_ms: i64) -> String {
    let Some(status) = uat_status(turns, root, now_ms) else { return String::new() };
    if !status.over {
        return format!("UAT handoff: {}; {} of session work since (limit {UAT_LIMIT_HOURS} h).", last_text(&status), hours_text(&status));
    }
    format!(
        "UAT HANDOFF OVERDUE: {}; the limit is {UAT_LIMIT_HOURS} h. Cut the work to the thinnest slice he can run and open the next reply with how long it has been and what blocks the handoff. Record it: {RECORD_USAGE}. {}",
        since_text(&status),
        elsewhere_hint()
    )
}

/// The mid-session notice from UAT_WARN_HOURS before the limit, "" before that; past the limit it is the orient line.
pub fn due_line(turns: &TurnStore, root: &str, now_ms: i64) -> String {
    let Some(status) = uat_status(turns, root, now_ms).filter(|s| !(s.hours < UAT_LIMIT_HOURS - UAT_WARN_HOURS)) else {
        return String::new();
    };
    if status.over {
        return orient_line(turns, root, now_ms);
    }
    format!(
        "UAT HANDOFF DUE: {}; at {UAT_LIMIT_HOURS} h the Stop check blocks. Steer the work now to the thinnest slice he can run, launch-check it, and record it: {RECORD_USAGE}. {}",
        since_text(&status),
        elsewhere_hint()
    )
}

/// The reply opens with a duration and a blocker.
pub fn opening_ok(reply: &str) -> bool {
    let head = js::utf16_prefix(jstext::trim(reply), OPEN_UNITS);
    pattern!(r"(?i)\bUAT\b|hand-?off").is_match(&head)
        && pattern!(r"(?i)\b\d+(?:\.\d+)?\s*(?:h|hrs?|hours?|days?|d)\b|\b(?:a|one|two|three|four|five|six|seven)\s+days?\b").is_match(&head)
        && pattern!(r"(?i)\b(?:blocked|blocks?|blocker|blocking|because|waiting)\b").is_match(&head)
}

pub fn overdue_block(status: &UatStatus, footer: &str) -> String {
    let since = match &status.last {
        Some(last) => format!("the last on record ({})", day(last)),
        None => "the first counted work, none on record here".to_string(),
    };
    let mut lines = vec![
        format!("BLOCKED (once): UAT HANDOFF OVERDUE (KIT-D184): {}; a session never works more than {UAT_LIMIT_HOURS} h without one.", since_text(status)),
        "  This reply must OPEN with how long it has been and what blocks the handoff, e.g.".to_string(),
        format!("  UAT handoff overdue: {} of work since {since}; blocked by: <what>.", hours_text(status)),
        format!("  Then move the work to the shortest path to something he can run, and record it: {RECORD_USAGE}"),
        "  A screenshot, plan, test result or push is not a handoff.".to_string(),
        format!("  {} Never tell him no UAT happened.", elsewhere_hint()),
    ];
    if !footer.is_empty() {
        lines.push(String::new());
        lines.push(footer.to_string());
    }
    lines.join("\n")
}

/// The block text, "" when the check passes or is spent.
pub fn stop_check(turns: &TurnStore, root: &str, reply: &str, stop_active: bool, now_ms: i64, footer: &dyn Fn() -> String) -> String {
    if stop_active {
        return String::new();
    }
    match uat_status(turns, root, now_ms) {
        Some(status) if status.over && !opening_ok(reply) => overdue_block(&status, &footer()),
        _ => String::new(),
    }
}
