//! UserPromptSubmit: a stop from the phone app that came with a message was a slip of the finger (KIT-T2537). There one tap
//! sends and one stops, on the same button, and a stop ends every agent. When the maintainer's message follows such a stop
//! at once, the session is told which agents it ended and to resume them. A stop with no message behind it stands.
//!
//! The transcript holds it all before the message reaches the hooks: a finish notice per ended agent, the harness's line
//! that names Remote Control, and the interruption.

use std::path::Path;

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::stop::turn_store;
use kit_base::jspath::Style;
use kit_base::local_path::is_local;
use kit_store::dispatch::harness_frames::harness_frame;
use kit_store::subagent_transcript::{is_id, tail_text};
use kit_store::tickets::js_text::date_parse;
use serde_json::{json, Value};

/// A message came at most 1.5 s after the slip it belongs to, and its hooks ran as late as 3.1 s after it.
const TOGETHER_MS: i64 = 5_000;
/// The rows of one stop are written within milliseconds of each other.
const ONE_STOP_MS: i64 = 2_000;
const TAIL_BYTES: u64 = 1024 * 1024;
const SLOT: &str = "accidental-stop";

pub struct AccidentalStop;

struct Ended {
    id: String,
    task: String,
}

fn at_ms(row: &Value) -> Option<i64> {
    date_parse(row["timestamp"].as_str()?)
}

fn is_interruption(row: &Value) -> bool {
    row["type"] == "user" && row["message"]["content"][0]["text"].as_str().is_some_and(|text| text.starts_with("[Request interrupted by user"))
}

fn is_from_the_app(row: &Value) -> bool {
    row["type"] == "system" && row["content"].as_str().is_some_and(|text| text.starts_with("Background task") && text.contains(" stopped from Remote Control:"))
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let rest = &text[text.find(open)? + open.len()..];
    Some(&rest[..rest.find(close)?])
}

/// The task the finish notice of `row` says was stopped, when `agents` holds its transcript: a shell has none.
fn ended(row: &Value, agents: &Path) -> Option<Ended> {
    let notice = row["content"].as_str().filter(|_| row["type"] == "queue-operation" && row["operation"] == "enqueue")?;
    if between(notice, "<status>", "</status>") != Some("killed") {
        return None;
    }
    let id = between(notice, "<task-id>", "</task-id>").filter(|id| is_id(id) && agents.join(format!("agent-{id}.jsonl")).is_file())?;
    let task = between(notice, "<summary>Task \"", "\" was stopped").unwrap_or("");
    Some(Ended { id: id.to_string(), task: task.to_string() })
}

/// When the newest stop came and the agents it ended, for one from the phone app no longer than `TOGETHER_MS` ago.
fn slip(transcript: &str, now_ms: i64) -> Option<(i64, Vec<Ended>)> {
    let tail = tail_text(transcript, TAIL_BYTES).ok()?;
    // A quick look first: most prompts follow no stop.
    if !tail.contains(" stopped from Remote Control:") {
        return None;
    }
    let rows: Vec<Value> = tail.lines().filter_map(|line| serde_json::from_str(line).ok()).collect();
    let stopped = at_ms(rows.iter().rev().find(|row| is_interruption(row))?)?;
    if !(0..=TOGETHER_MS).contains(&(now_ms - stopped)) {
        return None;
    }
    let of_it: Vec<&Value> = rows.iter().filter(|row| at_ms(row).is_some_and(|at| (at - stopped).abs() <= ONE_STOP_MS)).collect();
    if !of_it.iter().any(|row| is_from_the_app(row)) {
        return None;
    }
    let agents = Path::new(transcript.strip_suffix(".jsonl")?).join("subagents");
    Some((stopped, of_it.iter().filter_map(|row| ended(row, &agents)).collect()))
}

fn notice(after_ms: i64, ended: &[Ended]) -> String {
    let list: String = ended.iter().map(|one| format!("\n  {} \"{}\"", one.id, one.task)).collect();
    format!(
        "ACCIDENTAL STOP (KIT-T2537): this message came {:.1} s after a stop from the phone app, where Send and Stop are one button. \
         The stop ended {} agent(s), and was no decision about their work.\n\
         Resume every one of them this turn, unless this very message tells them to stop: SendMessage to each id, saying that the stop \
         was accidental, that its last call may have run in part, and to go on. Leave their file claims and queued builds as they are.{list}",
        after_ms as f64 / 1e3,
        ended.len()
    )
}

impl Check for AccidentalStop {
    fn name(&self) -> &'static str {
        "accidental-stop"
    }

    fn check_id(&self) -> &'static str {
        "accidental-stop"
    }

    fn run(&self, call: &Call) -> Verdict {
        let transcript = call.payload.text("transcript_path");
        // The finish notice of an ended agent can begin a turn too: only words he wrote make the stop a slip.
        if !call.agent().is_empty() || !is_local(transcript, Style::native()) || harness_frame(call.payload.prompt()) {
            return Ok(Answer::pass());
        }
        let Some((stopped, ended)) = slip(transcript, call.clock.now_ms).filter(|(_, ended)| !ended.is_empty()) else { return Ok(Answer::pass()) };
        let (store, session, told) = (turn_store(call), call.payload.session_id(), json!({ "stopped": stopped }));
        // Past the limit nobody reads the answer, so it is not noted as told.
        if call.time_is_up() || store.read(session, SLOT).as_ref() == Some(&told) {
            return Ok(Answer::pass());
        }
        store.write(session, &told, SLOT);
        Ok(Answer::pass().context(notice(call.clock.now_ms - stopped, &ended)))
    }
}
