//! UserPromptSubmit: a session refused twice or more by the same read or write check gets one line naming the replacement,
//! once per further refusal (hooks/habit-reminder-notice.mjs).

use hook_core::strictness::{read_events, HABITS};
use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::stop::field;
use kit_store::frameworks::block_once::first_sighting;
use serde_json::Value;

const REPEATS_TOLD_FROM: usize = 2;

pub struct HabitReminderNotice;

impl Check for HabitReminderNotice {
    fn name(&self) -> &'static str {
        "habit-reminder-notice"
    }

    fn check_id(&self) -> &'static str {
        "habit-reminder"
    }

    fn run(&self, call: &Call) -> Verdict {
        let session = field(call, "session_id");
        if session.is_empty() || !call.agent().is_empty() {
            return Ok(Answer::pass());
        }
        let lines: Vec<String> = repeated(&read_events(&call.env), session)
            .into_iter()
            .filter(|(check, _, count)| first_sighting(&format!("habit-{session}-{check}"), &count.to_string(), &call.env))
            .map(|(check, instead, count)| format!("Refused {count} times this session by {check}. {instead}."))
            .collect();
        Ok(if lines.is_empty() { Answer::pass() } else { Answer::pass().context(lines.join("\n")) })
    }
}

/// The habit checks that refused this session's main thread that often, first refused first: id, replacement and count.
fn repeated(events: &[Value], session: &str) -> Vec<(&'static str, &'static str, usize)> {
    fn text<'a>(event: &'a Value, key: &str) -> &'a str {
        event.get(key).and_then(Value::as_str).unwrap_or("")
    }
    let mut counts: Vec<(&str, &str, usize)> = Vec::new();
    for event in events {
        if text(event, "kind") != "block" || text(event, "session") != session || !text(event, "agent").is_empty() {
            continue;
        }
        let Some((check, instead)) = HABITS.iter().find(|(check, _)| *check == text(event, "check")) else { continue };
        match counts.iter_mut().find(|(known, ..)| known == check) {
            Some((.., count)) => *count += 1,
            None => counts.push((check, instead, 1)),
        }
    }
    counts.retain(|(.., count)| *count >= REPEATS_TOLD_FROM);
    counts
}
