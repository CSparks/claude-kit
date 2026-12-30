//! The pause of the checks in every session, which only the maintainer's own typed prompt starts (KIT-D248): "Pause the checks for
//! 30 minutes". There is no command for it. What a program of the same user forges, a transcript row or a request with the
//! lease's token, is not told from his prompt; [`Pauses::on`]'s log shows the words that started each pause.
//!
//! The service takes the order from the prompt event of a main session, and starts the pause once the transcript that event named
//! notes that a person typed that prompt in a window. Claude Code notes on each prompt where it came from, so the message of
//! another agent, a finish notice, a scheduled prompt and the prompt of a headless session start nothing.
//!
//! While it lasts no hook runs on the events that can refuse ([`Event::is_gate`]), so none keeps a record or changes a call
//! there either; the hooks of the other events go on, without their refusals. It lasts [`MOST_MINUTES`] at most and ends by
//! itself. It is held in the memory of the service alone: no file switches the checks off, and a service that starts has them on.

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use hook_core::outcome::REFUSED;
use hook_core::{Call, Event, Outcome};
use kit_base::iso_time::{date_parse, iso_string};
use kit_base::Clock;
use kit_store::dispatch::harness_frames::own_words;
use kit_store::subagent_transcript::tail_text;
use regex::Regex;
use serde_json::{json, Value};

use crate::files::lines_of;

pub const MOST_MINUTES: i64 = 120;
const MINUTE_MS: i64 = 60_000;
/// How far the note of an order in the transcript may lie from its event: prompts queued behind a turn are noted together,
/// minutes after the events of the first.
const NOTED_WITHIN_MS: i64 = 10 * MINUTE_MS;
/// How long after a pause the sessions are told that it is over.
const OVER_TOLD_MS: i64 = 60 * MINUTE_MS;
/// How much of the end of a transcript is searched for the prompt.
const TAIL_BYTES: u64 = 8 * 1024 * 1024;
/// The events whose answer reaches the agent and the person.
const TELLING: [Event; 3] = [Event::SessionStart, Event::UserPromptSubmit, Event::PostToolUse];
const OVER: &str = "Kit checks are ON again in every session: the pause is over.";
const UNCONFIRMED: &str = "Kit checks are still ON: a prompt here orders a pause, and it starts when this session's transcript shows that a person typed that prompt.";

/// A prompt that opens with the order, and what follows the order in its sentence.
fn sentence(verb: &str) -> Regex {
    let words = format!(
        r"(?i)^(?:(?:ok|okay|yes|please|now)[,.]?[ \t]+)*{verb}[ \t]+(?:(?:all|the|my|claude|kit|kit's)[ \t]+)*(?:checks|gates|hooks)\b([^\n.!;?]*\??)"
    );
    Regex::new(&words).expect("a fixed pattern")
}
static PAUSE: LazyLock<Regex> = LazyLock::new(|| sentence("pause"));
static RESUME: LazyLock<Regex> = LazyLock::new(|| sentence("resume"));
static LENGTH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[ \t,:]*(?:for[ \t]+)?(\d{1,4}|an?|one|two)[ \t]*(m|mins?|minutes?|h|hrs?|hours?)\b[^?]*$").expect("a fixed pattern")
});

/// The minutes the rest of an order names, [`MOST_MINUTES`] when there is no rest; `None` when it is no order.
fn minutes_of(rest: &str) -> Option<i64> {
    if rest.trim().is_empty() {
        return Some(MOST_MINUTES);
    }
    let length = LENGTH.captures(rest)?;
    let count: i64 = match length[1].to_ascii_lowercase().as_str() {
        "a" | "an" | "one" => 1,
        "two" => 2,
        digits => digits.parse().ok()?,
    };
    let unit = if length[2].to_ascii_lowercase().starts_with('h') { 60 } else { 1 };
    Some((count * unit).min(MOST_MINUTES)).filter(|minutes| *minutes > 0)
}

fn ordered_minutes(words: &str) -> Option<i64> {
    minutes_of(&PAUSE.captures(words)?[1])
}

fn orders_resume(words: &str) -> bool {
    RESUME.captures(words).is_some_and(|order| order[1].trim().is_empty())
}

/// Whether Claude Code notes on this row that a person typed it in a window.
fn is_typed(row: &Value) -> bool {
    row["origin"]["kind"] == "human"
        && (row["promptSource"] == "typed" || row["promptSource"] == "queued")
        && row["entrypoint"] == "cli"
        && row["isMeta"] != true
        && row["isSidechain"] != true
}

fn words_of(row: &Value) -> String {
    let content = &row["message"]["content"];
    let parts = content.as_array().into_iter().flatten().filter_map(|part| part["text"].as_str());
    own_words(&content.as_str().map_or_else(|| parts.collect::<Vec<_>>().join("\n"), str::to_string))
}

/// An order whose prompt the transcript has not confirmed yet.
#[derive(Clone)]
struct Order {
    words: String,
    minutes: i64,
    transcript: String,
    at: i64,
}

/// The id of the prompt a person typed that gives this order, unless it is among the `used`; `None` while there is none.
fn typed_prompt(order: &Order, used: &HashSet<String>) -> Option<String> {
    let text = tail_text(&order.transcript, TAIL_BYTES).ok()?;
    let id_of = |row: Value| {
        let sent = date_parse(row["timestamp"].as_str()?, 0)?;
        let is_it = row["type"] == "user" && is_typed(&row) && (sent - order.at).abs() <= NOTED_WITHIN_MS && words_of(&row) == order.words;
        row["uuid"].as_str().filter(|id| is_it && !used.contains(*id)).map(str::to_string)
    };
    text.lines().rev().filter_map(|line| serde_json::from_str(line).ok()).find_map(id_of)
}

#[derive(Default)]
struct State {
    paused: bool,
    /// When the pause ends, or ended.
    until: i64,
    /// What each session is told once: that the checks are paused, or that they are back.
    notice: String,
    told: HashSet<String>,
    /// The orders by session.
    orders: HashMap<String, Order>,
    /// The prompts that started a pause.
    used: HashSet<String>,
}

impl State {
    fn turn(&mut self, paused: bool, until: i64, notice: String) {
        (self.paused, self.until, self.notice) = (paused, until, notice);
        self.told.clear();
    }

    fn end(&mut self, now_ms: i64) {
        self.turn(false, now_ms, OVER.to_string());
    }
}

/// `Default` is a process that never pauses.
#[derive(Default)]
pub struct Pauses {
    state: Mutex<State>,
    /// One line for each pause.
    log: String,
}

impl Pauses {
    /// `log` keeps the pauses for the reader. A pause the service before this one held is over, and the sessions are told.
    pub fn on(log: &str, now_ms: i64) -> Pauses {
        let kept: Vec<Value> = lines_of(log).filter_map(|line| serde_json::from_str(&line).ok()).collect();
        let used = kept.iter().filter_map(|line| Some(line["prompt"].as_str()?.to_string())).collect();
        let mut state = State { used, ..State::default() };
        if kept.last().and_then(|line| line["until"].as_str()).and_then(|until| date_parse(until, 0)).is_some_and(|until| until > now_ms) {
            state.end(now_ms);
        }
        Pauses { state: Mutex::new(state), log: log.to_string() }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes an order from a prompt, starts the pause an earlier one ordered, and ends one whose time is over.
    pub fn hear(&self, call: &Call) {
        let (session, now_ms) = (call.payload.session_id(), call.clock.now_ms);
        if call.event() == Event::UserPromptSubmit && call.agent().is_empty() {
            self.take_order(call, session);
        }
        let waiting = { let state = self.state(); state.orders.get(session).map(|order| (order.clone(), state.used.clone())) };
        if let Some((order, used)) = waiting {
            let prompt = typed_prompt(&order, &used);
            if prompt.is_some() || now_ms - order.at > NOTED_WITHIN_MS {
                self.state().orders.remove(session);
            }
            if let Some(id) = prompt {
                self.start(&order, id, session, call.clock);
            }
        }
        let mut state = self.state();
        if state.paused && now_ms >= state.until {
            state.end(now_ms);
        }
    }

    fn take_order(&self, call: &Call, session: &str) {
        let words = own_words(call.payload.prompt());
        let mut state = self.state();
        if orders_resume(&words) {
            state.orders.clear();
            if state.paused {
                state.end(call.clock.now_ms);
            }
        }
        if let Some(minutes) = ordered_minutes(&words) {
            state.orders.insert(session.to_string(), Order { words, minutes, transcript: call.transcript(), at: call.clock.now_ms });
        }
    }

    fn start(&self, order: &Order, id: String, session: &str, clock: Clock) {
        let mut state = self.state();
        if !state.used.insert(id.clone()) {
            return;
        }
        let until = order.at + order.minutes * MINUTE_MS;
        let line = json!({ "at": iso_string(order.at), "until": iso_string(until), "session": session, "prompt": id, "words": order.words });
        // A pause that leaves no record is not started.
        if OpenOptions::new().append(true).create(true).open(&self.log).and_then(|mut log| writeln!(log, "{line}")).is_err() {
            return;
        }
        let local = iso_string(until + i64::from(clock.utc_offset_secs) * 1000);
        let notice = format!(
            "KIT CHECKS PAUSED until {} in every session, on the maintainer's typed command. Nothing is refused until then; the checks come back by themselves. He ends it sooner with the prompt: Resume the checks",
            &local[11..16]
        );
        state.turn(true, until, notice);
    }

    /// Whether this event goes unjudged: a gate, while the checks are paused.
    pub fn skips(&self, call: &Call) -> bool {
        let state = self.state();
        call.event().is_gate() && state.paused && call.clock.now_ms < state.until
    }

    /// The answer to an event with what this session is to be told, and without a refusal while the checks are paused.
    pub fn tell(&self, call: &Call, mut outcome: Outcome) -> Outcome {
        let event = call.event();
        let mut state = self.state();
        if state.paused && refuses(&outcome) {
            outcome = Outcome::default();
        }
        // What an event of a subagent says reaches that agent alone.
        let tells = TELLING.contains(&event) && call.agent().is_empty() && !state.notice.is_empty();
        let starts = event == Event::SessionStart;
        let is_news = state.paused || (!starts && call.clock.now_ms - state.until <= OVER_TOLD_MS);
        if tells && is_news && (state.told.insert(call.payload.session_id().to_string()) || starts) {
            outcome.stdout = with_notice(&outcome.stdout, event, &state.notice);
        }
        if event == Event::UserPromptSubmit && state.orders.get(call.payload.session_id()).is_some_and(|order| order.at == call.clock.now_ms) {
            outcome.stdout = with_notice(&outcome.stdout, event, UNCONFIRMED);
        }
        outcome
    }
}

fn refuses(outcome: &Outcome) -> bool {
    outcome.status == REFUSED || serde_json::from_str::<Value>(&outcome.stdout).is_ok_and(|said| said["decision"] == "block")
}

/// A hook's output that also shows `notice` to the person and gives it to the agent.
fn with_notice(stdout: &str, event: Event, notice: &str) -> String {
    let mut said = match serde_json::from_str::<Value>(stdout) {
        Ok(said) if said.is_object() => said,
        _ => json!({ "hookSpecificOutput": { "additionalContext": stdout.trim() } }),
    };
    let joined = |before: &Value| [notice, before.as_str().unwrap_or("")].join("\n").trim().to_string();
    said["systemMessage"] = joined(&said["systemMessage"]).into();
    said["hookSpecificOutput"]["additionalContext"] = joined(&said["hookSpecificOutput"]["additionalContext"]).into();
    said["hookSpecificOutput"]["hookEventName"] = event.name().into();
    said.to_string()
}

#[cfg(test)]
#[path = "pause_tests.rs"]
mod tests;
