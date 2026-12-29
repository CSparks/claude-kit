//! PostToolUse, UserPromptSubmit: tells the orchestrator of a subagent of its session that has done nothing for longer
//! than its last step may take (KIT-T2530). Each silence is told once. The session's transcripts are looked at at most
//! once a minute, so a notice comes with the orchestrator's first hook turn after the silence is long enough.

mod tail;

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::stop::turn_store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use tail::Owed;

const SCAN_EVERY_MS: i64 = 60_000;
/// Nobody waits on an agent whose file has not changed for this long.
const ABANDONED: Duration = Duration::from_secs(6 * 60 * 60);
const SLOT: &str = "quiet-agents";

pub struct QuietAgentNotice;

struct Found {
    id: String,
    label: String,
    owed: Owed,
}

/// What was last read of one transcript, good while its size and time of change stand.
#[derive(Deserialize, Serialize)]
struct Seen {
    len: u64,
    changed_ms: u128,
    owed: Option<Owed>,
}

fn label(folder: &Path, id: &str) -> String {
    let meta = fs::read_to_string(folder.join(format!("agent-{id}.meta.json"))).ok();
    let meta = meta.and_then(|text| serde_json::from_str::<Value>(&text).ok());
    meta.and_then(|meta| meta["description"].as_str().map(|text| format!(" \"{text}\""))).unwrap_or_default()
}

/// The agents silent past what their last step may take. A transcript is read only when it changed since `seen`.
fn scan(folder: &Path, now_ms: i64, seen: &mut Map<String, Value>, call: &Call) -> Vec<Found> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        if call.time_is_up() {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(id) = name.strip_prefix("agent-").and_then(|rest| rest.strip_suffix(".jsonl")) else { continue };
        let Ok(data) = entry.metadata() else { continue };
        let Ok(changed) = data.modified() else { continue };
        if SystemTime::now().duration_since(changed).is_ok_and(|age| age > ABANDONED) {
            continue;
        }
        let (len, changed_ms) = (data.len(), changed.duration_since(UNIX_EPOCH).map_or(0, |at| at.as_millis()));
        let held = seen.get(id).and_then(|value| Seen::deserialize(value).ok()).filter(|held| held.len == len && held.changed_ms == changed_ms);
        let read = held.unwrap_or_else(|| {
            let read = Seen { len, changed_ms, owed: tail::owed(&entry.path()) };
            seen.insert(id.to_string(), json!(read));
            read
        });
        let owed = read.owed;
        let Some(owed) = owed.filter(|owed| now_ms - owed.since_ms >= owed.ceiling_ms) else { continue };
        found.push(Found { id: id.to_string(), label: label(folder, id), owed });
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

fn line(found: &Found, now_ms: i64) -> String {
    let Found { id, label, owed } = found;
    let minutes = (now_ms - owed.since_ms) / 60_000;
    let shell = ["Bash call", "PowerShell call"].iter().any(|call| owed.last_action.starts_with(call));
    let prompt = if shell {
        "A shell call silent this long is usually held by a permission prompt: ask the maintainer to answer the one on screen for that command; \
         only with none there"
    } else {
        "Look for a permission prompt waiting on screen; else"
    };
    format!(
        "AGENT QUIET {minutes} min: {id}{label}. Last: {}. It is still listed as running and reads no queued message. \
         {prompt} TaskStop {id}, then SendMessage to it with what it missed.",
        owed.last_action
    )
}

impl Check for QuietAgentNotice {
    fn name(&self) -> &'static str {
        "quiet-agent-notice"
    }

    fn check_id(&self) -> &'static str {
        "quiet-agent"
    }

    fn run(&self, call: &Call) -> Verdict {
        let transcript = call.payload.text("transcript_path");
        let Some(session) = transcript.strip_suffix(".jsonl").filter(|_| call.agent().is_empty()) else {
            return Ok(Answer::pass());
        };
        let folder = Path::new(session).join("subagents");
        if !folder.is_dir() {
            return Ok(Answer::pass());
        }
        let now_ms = call.clock.now_ms;
        let store = turn_store(call);
        let mut state = store.read(session, SLOT).filter(Value::is_object).unwrap_or_else(|| json!({}));
        // A stopped agent may leave nothing in its transcript, so the stop is kept from the call that made it.
        if call.payload.tool_name() == "TaskStop" {
            let input = call.payload.tool_input();
            if let Some(id) = ["task_id", "shell_id"].iter().find_map(|key| input.get(*key).and_then(Value::as_str)) {
                state["stopped"][id] = json!(now_ms);
                store.write(session, &state, SLOT);
            }
        }
        if state["scanned"].as_i64().is_some_and(|at| (0..SCAN_EVERY_MS).contains(&(now_ms - at))) {
            return Ok(Answer::pass());
        }
        let mut told: Map<String, Value> = state["told"].as_object().cloned().unwrap_or_default();
        let mut seen: Map<String, Value> = state["seen"].as_object().cloned().unwrap_or_default();
        let mut lines = Vec::new();
        for found in scan(&folder, now_ms, &mut seen, call) {
            let since = found.owed.since_ms;
            let stopped = state["stopped"][&found.id].as_i64().is_some_and(|at| at >= since);
            if stopped || told.get(&found.id).and_then(Value::as_i64) == Some(since) {
                continue;
            }
            told.insert(found.id.clone(), json!(since));
            lines.push(line(&found, now_ms));
        }
        state["scanned"] = json!(now_ms);
        state["told"] = Value::Object(told);
        state["seen"] = Value::Object(seen);
        store.write(session, &state, SLOT);
        Ok(if lines.is_empty() { Answer::pass() } else { Answer::pass().context(lines.join("\n")) })
    }
}
