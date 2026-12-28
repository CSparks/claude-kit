//! What a queued build prints of the machine's builds (scripts/broker/build-status.mjs): the budget, each hold with its
//! project and command, each build waiting and why.

use serde_json::Value;

use super::build_grant::{cores_of, is_long_hold, Room};
use super::build_slot_store::UNREADABLE;
use super::iso_time::date_parse;
use super::queue_order::text;
use crate::build_budget::Limits;
use crate::js_value;

const MS_PER_SECOND: f64 = 1000.0;
const MS_PER_MINUTE: i64 = 60_000;

fn since_ms(record: &Value, now_ms: i64) -> i64 {
    date_parse(text(record, "ts")).map_or(0, |ts| (now_ms - ts).max(0))
}

fn seconds(ms: f64) -> String {
    format!("{}s", (ms / MS_PER_SECOND).round())
}

fn unreadable(hold: &Value) -> Option<String> {
    (hold.get(UNREADABLE).is_some()).then(|| format!("a hold record still being written ({})", text(hold, "name")))
}

/// Phase, live compilers and CPU used against cores charged; empty for a hold with no phase.
pub fn phase_text(hold: &Value) -> String {
    let phase = match text(hold, "phase") {
        "" => return String::new(),
        "running" => "running tests",
        other => other,
    };
    let number = |key: &str| hold.get(key).and_then(Value::as_f64);
    let shown = |key: &str| hold.get(key).map_or_else(String::new, js_value::string);
    let full = if hold.get("full").is_some() { shown("full") } else { shown("jobs") };
    let using = number("cores").map_or_else(String::new, |cores| format!(", using {cores:.1} now"));
    let cpu = number("cpuMs").map_or_else(String::new, |ms| format!(", live cpu {}", seconds(ms)));
    format!("{phase}, {} rustc (charged {} of {full}{using}{cpu})", number("rustc").unwrap_or(0.0), shown("jobs"))
}

/// One line on who holds cores, from which root and for how long.
pub fn describe_holder(hold: &Value, budget: i64, now_ms: i64) -> String {
    if let Some(words) = unreadable(hold) {
        return format!("held by {words}");
    }
    let (cwd, label, doing) = (text(hold, "cwd"), text(hold, "label"), phase_text(hold));
    let job = label.strip_prefix(&format!("{cwd}: ")).unwrap_or(label);
    let doing = if doing.is_empty() { doing } else { format!(", {doing}") };
    format!("held by pid {} on {} cores for {}, root {cwd}, job {job}{doing}", hold["pid"], cores_of(hold, budget), seconds(since_ms(hold, now_ms) as f64))
}

fn detail_line(hold: &Value, now_ms: i64) -> String {
    let named = |words: &str, key: &str| Some(text(hold, key)).filter(|t| !t.is_empty()).map(|t| format!("{words} {t}"));
    let parts = [
        Some(phase_text(hold)).filter(|t| !t.is_empty()),
        named("started by", "by"),
        named("root", "cwd"),
        Some(format!("held {} min", since_ms(hold, now_ms) / MS_PER_MINUTE)),
        is_long_hold(hold, now_ms).then(|| "PAST THE 5-MINUTE CEILING".to_string()),
    ];
    format!("    {}", parts.into_iter().flatten().collect::<Vec<_>>().join("; "))
}

/// The whole readout. `waiting` is each queued build with the reason it waits.
pub fn format_snapshot(limits: &Limits, room: Room, waiting: &[(Value, String)]) -> String {
    let (budget, now_ms) = (limits.budget, room.now_ms);
    let game = if limits.game { format!("; a game is running, builds yield {} of {}", limits.full - budget, limits.full) } else { String::new() };
    let mut lines = vec![format!("build budget: {budget} of {} cores ({} always free){game}", limits.physical, limits.reserve)];
    lines.push(if room.holds.is_empty() { "building: nobody".to_string() } else { format!("building {}/{budget} cores:", room.taken()) });
    for hold in room.holds {
        match unreadable(hold) {
            Some(words) => lines.push(format!("  {budget:>2} cores  {words}")),
            None => {
                lines.push(format!("  {:>2} cores  pid {}  {}  {}", cores_of(hold, budget), hold["pid"], seconds(since_ms(hold, now_ms) as f64), text(hold, "label")));
                lines.push(detail_line(hold, now_ms));
            }
        }
    }
    lines.push(if waiting.is_empty() { "waiting: nobody".to_string() } else { format!("waiting {}:", waiting.len()) });
    for (ticket, reason) in waiting {
        let want = cores_of(ticket, budget).min(budget);
        lines.push(format!("  want {want}  pid {}  {}  {}  -- waits for {reason}", ticket["pid"], seconds(since_ms(ticket, now_ms) as f64), text(ticket, "label")));
    }
    lines.join("\n")
}
