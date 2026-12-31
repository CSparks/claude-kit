//! A message held back while its recipient's edits are out is kept and handed over by the kit (KIT-T2667): with the answers
//! of the recipient's next tool round, or at its hand-back when no round comes first. A hook's words join the answers of a
//! round and cut none of its calls, which a message sent by the harness does.
//!
//! A message leaves the store only when the recipient's transcript holds it: an answer given past its time reaches nobody.

use std::sync::{Mutex, PoisonError};

use hook_core::{Answer, Call, Check, Event, Verdict};
use kit_store::subagent_transcript::{is_id, tail_text};
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

/// By when the transcript holds what a hook has said.
const WRITTEN_WITHIN_MS: i64 = 60_000;
const TAIL_BYTES: u64 = 1024 * 1024;
/// The answers of one round come side by side, and one of them carries the message.
static TURN: Mutex<()> = Mutex::new(());

pub const KEPT: &dyn Check = &KeptMessage;

struct KeptMessage;

fn slot_of(agent: &str) -> String {
    format!("kept-messages-{agent}")
}

/// Keeps `text` for `agent` of the call's session; whether it is in the store.
pub(crate) fn keep(call: &Call, agent: &str, text: &str) -> bool {
    let session = call.payload.session_id();
    if session.is_empty() || !is_id(agent) || text.trim().is_empty() {
        return false;
    }
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let (store, slot) = (TurnStore::of(&call.env), slot_of(agent));
    let mut kept = messages(&store, session, &slot);
    if !kept.iter().any(|one| one["text"] == text) {
        let id = format!("kept-{}-{}", call.clock.now_ms, kept.len());
        kept.push(json!({ "id": id, "at": call.iso_now(), "from": call.agent(), "text": text }));
        store.write(session, &Value::from(kept.clone()), &slot);
    }
    messages(&store, session, &slot) == kept
}

fn messages(store: &TurnStore, session: &str, slot: &str) -> Vec<Value> {
    store.read(session, slot).and_then(|kept| kept.as_array().cloned()).unwrap_or_default()
}

fn told(one: &Value) -> String {
    let from = one["from"].as_str().filter(|from| !from.is_empty()).map_or_else(|| "the session that coordinates you".to_string(), |from| format!("agent {from}"));
    format!(
        "MESSAGE FOR YOU ({}), sent at {} by {from} with SendMessage and kept until now, because edits of yours were on their way (KIT-T2667). Read it as if it came now:\n{}",
        one["id"].as_str().unwrap_or(""),
        one["at"].as_str().unwrap_or(""),
        one["text"].as_str().unwrap_or("")
    )
}

/// The kept messages the agent has not read, each noted as handed over at this call.
fn due(call: &Call, agent: &str) -> Vec<String> {
    let session = call.payload.session_id();
    if session.is_empty() || !is_id(agent) {
        return Vec::new();
    }
    let (store, slot) = (TurnStore::of(&call.env), slot_of(agent));
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut kept = messages(&store, session, &slot);
    if kept.is_empty() || call.time_is_up() {
        return Vec::new();
    }
    let now = call.clock.now_ms;
    let transcript = tail_text(&call.transcript(), TAIL_BYTES).unwrap_or_default();
    kept.retain(|one| one["given"].is_null() || !transcript.contains(one["id"].as_str().unwrap_or("")));
    let mut said = Vec::new();
    // No later round follows a hand-back, so nothing unread waits for one.
    let is_last = call.event() != Event::PostToolUse;
    for one in &mut kept {
        if is_last || one["given"].as_i64().is_none_or(|given| now - given > WRITTEN_WITHIN_MS) {
            one["given"] = now.into();
            said.push(told(one));
        }
    }
    if kept.is_empty() {
        store.clear(session, &slot);
    } else {
        store.write(session, &Value::from(kept), &slot);
    }
    said
}

impl Check for KeptMessage {
    fn name(&self) -> &'static str {
        "kept-message"
    }

    fn check_id(&self) -> &'static str {
        "resume"
    }

    fn run(&self, call: &Call) -> Verdict {
        let agent = call.agent();
        // A stop refused once is let go, whatever its transcript holds.
        let passes = agent.is_empty() || call.event() == Event::SubagentStop && call.payload.stop_hook_active();
        let said = if passes { Vec::new() } else { due(call, &agent) };
        if said.is_empty() {
            return Ok(Answer::pass());
        }
        let said = said.join("\n\n");
        Ok(if call.event() == Event::PostToolUse {
            Answer::pass().context(said)
        } else {
            Answer::refuse(format!("\nBefore your report goes out, take in what was kept for you; then hand back again.\n{said}\n"))
        })
    }
}
