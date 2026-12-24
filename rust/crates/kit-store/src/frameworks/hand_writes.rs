//! The session's hand-write ledger (hooks/lib/hand-writes.mjs): source files a shell call changed, which the pre-write
//! gate never judged. A flag belongs to the call that raised it. Machine-local turn state, append-only.
//!
//! This module is the ledger; `pending` says which files a commit may not carry yet.

use serde_json::{json, Value};

use crate::turn_state::TurnStore;

pub mod pending;

#[cfg(test)]
mod tests;

const WITHDRAW: &str = "withdraw";
const CLEAR: &str = "clear";
const CODEX: &str = "codex";
const UNJUDGED: &str = "unjudged";
const REFUSED: &str = "refused";

const REMEDY: &str = "To commit a listed file, re-save it through Edit or Write first: until then a commit holding it is refused.";
const CODEX_REMEDY: &str = "A file a Codex session wrote that is no part of your work stays as it is: leave it out, and commit your own paths by name (git commit -- <path> ...).";

/// An id as a slot name part: each UTF-16 unit outside `[A-Za-z0-9_-]` becomes `_`.
pub(crate) fn safe_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c.to_string() } else { "_".repeat(c.len_utf16()) }).collect()
}

/// What to do about a held file, the same words in the block and the commit refusal.
pub fn hold_remedy(codex: bool) -> Vec<&'static str> {
    if codex {
        vec![REMEDY, CODEX_REMEDY]
    } else {
        vec![REMEDY]
    }
}

fn slot_of(session: &str) -> String {
    format!("handwrites-{}", safe_name(session))
}

/// A call's snapshot slot.
pub fn snapshot_slot(session: &str, call: &str) -> String {
    format!("hwsnap-{}-{}", safe_name(session), safe_name(call))
}

/// True for the end of a shell call, whether it worked or failed.
pub fn is_post_event(payload: &Value) -> bool {
    match payload.get("hook_event_name") {
        Some(name) => matches!(name.as_str(), Some("PostToolUse" | "PostToolUseFailure")),
        None => payload.get("tool_response").is_some(),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Flag {
    pub ts: f64,
    pub codex: bool,
    pub unjudged: bool,
}

/// `flags`: path to (owner, flag) for every path still flagged, both in the order first flagged; `ended`: the slots of
/// calls the launcher noted; `refused`: the slots of calls a PreToolUse hook blocked, which never ran.
#[derive(Debug, Default)]
pub struct Ledger {
    pub flags: Vec<(String, Vec<(String, Flag)>)>,
    pub ended: Vec<String>,
    pub refused: Vec<String>,
}

impl Ledger {
    pub fn owners(&self, path: &str) -> Option<&[(String, Flag)]> {
        self.flags.iter().find(|(p, _)| p == path).map(|(_, owners)| owners.as_slice())
    }

    fn apply(&mut self, record: &Value) {
        let text = |key: &str| record.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let (path, owner) = (text("p"), text("o"));
        let at = self.flags.iter().position(|(p, _)| *p == path);
        match record.get("op").and_then(Value::as_str) {
            Some(UNJUDGED) => self.ended.push(owner),
            Some(REFUSED) => self.refused.push(owner),
            Some(CLEAR) => {
                if let Some(at) = at {
                    self.flags.remove(at);
                }
            }
            Some(CODEX) => {
                if let Some(flag) = at.and_then(|at| self.flags[at].1.iter_mut().find(|(o, _)| *o == owner)) {
                    flag.1.codex = true;
                }
            }
            Some(WITHDRAW) => {
                if let Some(at) = at {
                    self.flags[at].1.retain(|(o, _)| *o != owner);
                    if self.flags[at].1.is_empty() {
                        self.flags.remove(at);
                    }
                }
            }
            _ => {
                let ts = record.get("ts").and_then(Value::as_f64).unwrap_or(0.0);
                let unjudged = record.get("u").is_some_and(|u| u.as_bool() != Some(false) && !u.is_null());
                let flag = Flag { ts, codex: false, unjudged };
                let at = at.unwrap_or_else(|| {
                    self.flags.push((path, Vec::new()));
                    self.flags.len() - 1
                });
                let owners = &mut self.flags[at].1;
                match owners.iter_mut().find(|(o, _)| *o == owner) {
                    Some(held) => held.1 = flag,
                    None => owners.push((owner, flag)),
                }
            }
        }
    }
}

/// The records of a state file an older hook version wrote.
fn legacy_records(turns: &TurnStore, root: &str, slot: &str) -> Vec<Value> {
    let state = turns.read(root, slot).unwrap_or_default();
    let files = state.get("files").and_then(Value::as_array);
    files
        .into_iter()
        .flatten()
        .map(|p| {
            let ts = p.as_str().and_then(|name| state.get("at")?.get(name)).cloned().unwrap_or_else(|| json!(0));
            json!({ "p": p, "ts": ts, "o": "" })
        })
        .collect()
}

pub fn ledger_of(turns: &TurnStore, root: &str, session: &str) -> Ledger {
    let slot = slot_of(session);
    let mut ledger = Ledger::default();
    for record in legacy_records(turns, root, &slot).iter().chain(&turns.read_records(root, &slot)) {
        ledger.apply(record);
    }
    ledger
}

fn append(turns: &TurnStore, root: &str, session: &str, records: impl IntoIterator<Item = Value>) {
    let slot = slot_of(session);
    for record in records {
        turns.append_record(root, &slot, &record);
    }
}

/// The flagged paths.
pub fn hand_writes(turns: &TurnStore, root: &str, session: &str) -> Vec<String> {
    if session.is_empty() {
        return Vec::new();
    }
    ledger_of(turns, root, session).flags.into_iter().map(|(path, _)| path).collect()
}

/// What holds each of `held`: `shell`, `codex` or `unjudged`.
pub fn hold_kinds(turns: &TurnStore, root: &str, session: &str, held: &[String]) -> Vec<(String, &'static str)> {
    let ledger = ledger_of(turns, root, session);
    held.iter()
        .map(|path| {
            let kind = match ledger.owners(path) {
                None => UNJUDGED,
                Some(owners) if owners.iter().all(|(_, f)| f.codex) => CODEX,
                Some(owners) if owners.iter().all(|(_, f)| f.unjudged) => UNJUDGED,
                Some(_) => "shell",
            };
            (path.clone(), kind)
        })
        .collect()
}

pub fn add_hand_writes(turns: &TurnStore, root: &str, session: &str, rels: &[String], now_ms: i64, owner: &str) {
    if !session.is_empty() {
        append(turns, root, session, rels.iter().map(|p| json!({ "p": p, "ts": now_ms, "o": owner })));
    }
}

pub fn withdraw_hand_writes(turns: &TurnStore, root: &str, session: &str, rels: &[String], owner: &str) {
    if !session.is_empty() {
        append(turns, root, session, rels.iter().map(|p| json!({ "p": p, "o": owner, "op": WITHDRAW })));
    }
}

/// A label for the refusal's words; it excuses nothing.
pub fn note_codex_accounted(turns: &TurnStore, root: &str, session: &str, rels: &[String], owner: &str) {
    if !session.is_empty() {
        append(turns, root, session, rels.iter().map(|p| json!({ "p": p, "o": owner, "op": CODEX })));
    }
}

/// A call that can write ended without its tree comparison.
pub fn note_unjudged(turns: &TurnStore, root: &str, session: &str, slot: &str, ts: i64) {
    if !session.is_empty() {
        append(turns, root, session, [json!({ "o": slot, "ts": ts, "op": UNJUDGED })]);
    }
}

/// A PreToolUse hook blocked the call in `slot`: it never ran, so its snapshot judges nothing.
pub fn note_refused(turns: &TurnStore, root: &str, session: &str, slot: &str) {
    if !session.is_empty() {
        append(turns, root, session, [json!({ "o": slot, "op": REFUSED })]);
        turns.clear(root, slot);
    }
}

/// Drops every flag on a file.
pub fn clear_hand_write(turns: &TurnStore, root: &str, session: &str, rel: &str) {
    if !session.is_empty() && !rel.is_empty() && ledger_of(turns, root, session).owners(rel).is_some() {
        append(turns, root, session, [json!({ "p": rel, "op": CLEAR })]);
    }
}
