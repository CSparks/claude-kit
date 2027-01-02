//! How large an agent is, and what its run cost (KIT-D254). A step is one request to the model; its context is what that
//! request read: new input, cache read and cache creation tokens.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::sync::{Mutex, PoisonError};

use kit_base::{local_files, Env};
use serde_json::{json, Value};

use crate::subagent_transcript::tail_text;
use crate::turn_state::TurnStore;

/// How much of a transcript's end is read, the next size only when a large result followed the last step.
const TAILS: [u64; 2] = [256 * 1024, 4 * 1024 * 1024];
/// A step that newly caches more than this, and more than it reads, built its context again.
const REBUILD_TOKENS: u64 = 50_000;
const REBUILDS_WASTEFUL: usize = 3;
const NOTICE_SLOT: &str = "agent-run-costs";
static NOTICES: Mutex<()> = Mutex::new(());

fn count(usage: &Value, key: &str) -> u64 {
    usage.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn context_of(usage: &Value) -> u64 {
    ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"].iter().map(|key| count(usage, key)).sum()
}

/// The row of a transcript line that records a step; None for any other line and for one the harness made up.
fn step_of(line: &str) -> Option<Value> {
    if !line.contains("\"usage\"") {
        return None;
    }
    let row: Value = serde_json::from_str(line).ok()?;
    (row["type"] == "assistant" && context_of(&row["message"]["usage"]) > 0).then_some(row)
}

/// The row of the last step in the transcript at `path`, read from its end.
pub fn last_step(path: &str) -> Option<Value> {
    TAILS.iter().find_map(|&most| tail_text(path, most).ok()?.lines().rev().find_map(step_of))
}

/// The context of the last step.
pub fn context_size(path: &str) -> Option<u64> {
    last_step(path).map(|row| context_of(&row["message"]["usage"]))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunCost {
    pub steps: usize,
    pub average_context: u64,
    pub reread: u64,
    /// The first step builds the context and is not counted.
    pub rebuilds: usize,
}

impl RunCost {
    /// What the run of the transcript at `path` cost, whatever its size; None when it shows no step.
    pub fn of(path: &str) -> Option<RunCost> {
        let mut lines = BufReader::new(local_files::open(path).ok()?);
        // The rows of one message repeat its usage; the last one is whole.
        let (mut steps, mut at, mut bytes) = (Vec::<Value>::new(), HashMap::<String, usize>::new(), Vec::new());
        while lines.read_until(b'\n', &mut bytes).ok()? > 0 {
            if let Some(row) = step_of(&String::from_utf8_lossy(&bytes)) {
                let message = &row["message"];
                let id = message.get("id").or_else(|| row.get("uuid")).and_then(Value::as_str).unwrap_or("").to_string();
                let usage = message["usage"].clone();
                match at.get(&id) {
                    Some(&index) => steps[index] = usage,
                    None => {
                        at.insert(id, steps.len());
                        steps.push(usage);
                    }
                }
            }
            bytes.clear();
        }
        if steps.is_empty() {
            return None;
        }
        let built = |usage: &&Value| {
            let new = count(usage, "cache_creation_input_tokens");
            new > REBUILD_TOKENS && new > count(usage, "cache_read_input_tokens")
        };
        Some(RunCost {
            steps: steps.len(),
            average_context: steps.iter().map(context_of).sum::<u64>() / steps.len() as u64,
            reread: steps.iter().map(|usage| count(usage, "cache_read_input_tokens")).sum(),
            rebuilds: steps.iter().skip(1).filter(built).count(),
        })
    }

    /// An average step as large as an agent that gets no new job, or a context built again and again.
    pub fn wasteful(&self, large: u64) -> bool {
        self.average_context >= large || self.rebuilds >= REBUILDS_WASTEFUL
    }

    pub fn line(&self, agent: &str) -> String {
        format!(
            "AGENT RUN WASTEFUL (KIT-D254): {agent}: {} steps, {} average context, {} tokens re-read, {} full rebuild(s).",
            self.steps,
            tokens(self.average_context),
            tokens(self.reread),
            self.rebuilds
        )
    }
}

pub fn tokens(count: u64) -> String {
    match count {
        1_000_000.. => format!("{:.1}M", count as f64 / 1e6),
        _ => format!("{}k", count / 1000),
    }
}

/// Keeps one line about `agent` for the session's coordinator; a later run of the agent replaces it.
pub fn keep_notice(env: &Env, session: &str, agent: &str, line: &str) {
    let _turn = NOTICES.lock().unwrap_or_else(PoisonError::into_inner);
    let store = TurnStore::of(env);
    let mut kept = store.read(session, NOTICE_SLOT).and_then(|kept| kept.as_array().cloned()).unwrap_or_default();
    kept.retain(|one| one["agent"] != agent);
    kept.push(json!({ "agent": agent, "line": line }));
    store.write(session, &Value::from(kept), NOTICE_SLOT);
}

/// The kept lines, which are then gone.
pub fn take_notices(env: &Env, session: &str) -> Vec<String> {
    let _turn = NOTICES.lock().unwrap_or_else(PoisonError::into_inner);
    let store = TurnStore::of(env);
    let Some(kept) = store.read(session, NOTICE_SLOT) else { return Vec::new() };
    store.clear(session, NOTICE_SLOT);
    kept.as_array().into_iter().flatten().filter_map(|one| one["line"].as_str().map(str::to_string)).collect()
}
