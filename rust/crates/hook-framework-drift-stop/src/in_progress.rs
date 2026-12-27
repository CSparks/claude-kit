//! Work the session's own agents still have in hand: a file or commit whose writers are all agents, one of them running
//! now or ended with a build it named still queued or running. Such work is listed and does not hold the stop; whatever
//! cannot be shown to be in hand does (KIT-T2330).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::time::UNIX_EPOCH;

use hook_session_rules::blocks_hit::agent_report;
use hook_session_rules::handback::broker_dir;
use kit_base::jspath::{self, Style};
use kit_broker::builds::detached_run::read_run;
use kit_broker::finished_log::read_finished;
use kit_broker::slots::submissions::read_submissions;
use kit_store::tickets::agent_roster::{read_agents, AGENT_ROSTER_TAIL};
use serde_json::Value;

use crate::own_runs::Runs;
use crate::writes::{normal_path, Writes, Written, MAIN_THREAD};

/// A transcript silent this long is of no running agent.
const RUNNING_IDLE_MS: i64 = 90 * 60 * 1000;
/// How long a named build keeps its ended agent's work in hand.
const PENDING_MS: i64 = 2 * 60 * 60 * 1000;
const TAIL_BYTES: u64 = 256 * 1024;
const WIDEN: u64 = 8;
const ID_SHOWN: usize = 8;
/// Roster statuses of an agent that was cut off.
const CUT_OFF: [&str; 3] = ["killed", "stale", "error"];
const HANDBACK_TOOL: &str = "SubagentHandback";

pub struct Agents {
    subagents: String,
    root: String,
    now_ms: i64,
    cut_off: Option<HashSet<String>>,
    known: HashMap<String, bool>,
    /// Agents, by id or name, that work on nothing whatever their transcript says.
    held: HashSet<String>,
    runs: Runs,
}

impl Agents {
    pub fn new(transcript: &str, root: &str, now_ms: i64) -> Agents {
        let session = transcript.strip_suffix(".jsonl").unwrap_or(transcript);
        let subagents = jspath::join(Style::native(), &[session, "subagents"]);
        Agents { subagents, root: root.to_string(), now_ms, cut_off: None, known: HashMap::new(), held: HashSet::new(), runs: Runs::default() }
    }

    pub fn holding(self, held: HashSet<String>) -> Agents {
        Agents { held, ..self }
    }

    fn is_held(&self, agent: &str) -> bool {
        if self.held.is_empty() {
            return false;
        }
        let meta = std::fs::read(jspath::join(Style::native(), &[&self.subagents, &format!("agent-{agent}.meta.json")]));
        let named = meta.ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        self.held.contains(agent) || named.and_then(|meta| meta["name"].as_str().map(|name| self.held.contains(name))).unwrap_or(false)
    }

    /// The agent that has the write in hand, None when the main thread wrote the file too, a write is undated or no
    /// writer of it still works or has a run of its own on the crate of `file`. `checkout` is where its builds may be
    /// recorded besides the project.
    pub fn holder(&mut self, write: &Written, checkout: &str, file: &str) -> Option<String> {
        if write.at_ms.is_none() || write.writers.contains(MAIN_THREAD) {
            return None;
        }
        let holds = |agent: &&String| self.works(agent, checkout) || self.runs_for(agent, file);
        write.writers.iter().find(holds).map(|agent| agent.chars().take(ID_SHOWN).collect())
    }

    /// A writer that ended, not one cut off or told to hold, whose job or run on the file's crate has no end.
    fn runs_for(&mut self, agent: &str, file: &str) -> bool {
        let transcript = jspath::join(Style::native(), &[&self.subagents, &format!("agent-{agent}.jsonl")]);
        let recent = self.idle_ms(&transcript).is_some_and(|idle| idle <= PENDING_MS);
        recent && !self.is_held(agent) && !self.cut_off(agent) && self.runs.live(&self.root, agent, file, self.now_ms - PENDING_MS)
    }

    /// The newest ended run of `agent` over `file`, as the notice says it.
    pub fn last_ended(&mut self, agent: &str, file: &str) -> Option<String> {
        self.runs.last_ended(&self.root, agent, file, self.now_ms - PENDING_MS)
    }

    fn idle_ms(&self, transcript: &str) -> Option<i64> {
        let at = std::fs::metadata(transcript).and_then(|meta| meta.modified()).ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(self.now_ms - at.as_millis() as i64)
    }

    fn works(&mut self, agent: &str, checkout: &str) -> bool {
        if let Some(known) = self.known.get(agent) {
            return *known;
        }
        let file = jspath::join(Style::native(), &[&self.subagents, &format!("agent-{agent}.jsonl")]);
        let idle = self.idle_ms(&file);
        let works = !self.is_held(agent) && idle.is_some_and(|idle| self.is_running(agent) || (idle <= PENDING_MS && self.awaits_a_build(&file, checkout)));
        self.known.insert(agent.to_string(), works);
        works
    }

    /// The agent's turn is under way: not over, not cut off and not silent too long.
    fn is_running(&mut self, agent: &str) -> bool {
        let file = jspath::join(Style::native(), &[&self.subagents, &format!("agent-{agent}.jsonl")]);
        self.idle_ms(&file).is_some_and(|idle| idle <= RUNNING_IDLE_MS) && !self.cut_off(agent) && !has_ended(&file)
    }

    /// An agent that wrote a file under `folder` and whose turn is under way.
    pub fn running_in(&mut self, written: &Writes, folder: &str) -> Option<String> {
        let below = format!("{}/", normal_path(folder));
        let here = written.iter().filter(|(file, _)| file.starts_with(&below));
        let writers: BTreeSet<&String> = here.flat_map(|(_, write)| &write.writers).filter(|agent| *agent != MAIN_THREAD).collect();
        writers.into_iter().find(|agent| self.is_running(agent)).map(|agent| agent.chars().take(ID_SHOWN).collect())
    }

    fn cut_off(&mut self, agent: &str) -> bool {
        let root = &self.root;
        let ids = self.cut_off.get_or_insert_with(|| {
            let cut = |status: &Value| status.as_str().is_some_and(|status| CUT_OFF.contains(&status));
            read_agents(root, AGENT_ROSTER_TAIL, None)
                .iter()
                .filter(|row| row.get("status").is_some_and(cut) && !row.contains_key("resumedAt"))
                .filter_map(|row| row.get("id").and_then(Value::as_str).map(str::to_string))
                .collect()
        });
        ids.contains(agent)
    }

    /// The agent's report names a build that is recorded and has no end.
    fn awaits_a_build(&self, transcript: &str, checkout: &str) -> bool {
        let report = agent_report(transcript);
        let names: HashSet<&str> =
            report.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).filter(|word| word.contains('-')).collect();
        [self.root.as_str(), checkout].iter().any(|root| {
            let dir = broker_dir(root);
            let ledger = read_submissions(&dir);
            let ended: HashSet<String> = read_finished(&dir).into_iter().map(|line| line.job).collect();
            names.iter().any(|name| {
                let recorded = ledger.iter().any(|row| row.get("id").and_then(Value::as_str) == Some(name)) || read_run(root, name).is_some();
                recorded && !ended.contains(*name)
            })
        })
    }
}

/// The last `bytes` of a file, "" when it cannot be read.
pub fn tail(file: &str, bytes: u64) -> String {
    let mut read = Vec::new();
    let done = File::open(file).and_then(|mut open| {
        let length = open.metadata()?.len();
        open.seek(SeekFrom::Start(length.saturating_sub(bytes)))?;
        open.read_to_end(&mut read)
    });
    if done.is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&read).into_owned()
}

/// True unless the transcript's last turn is still under way. A single row, a picture a tool returned, can be longer
/// than the tail first read, so the tail widens until a row says; a transcript that never says counts as ended.
fn has_ended(file: &str) -> bool {
    let length = std::fs::metadata(file).map_or(0, |meta| meta.len());
    let mut window = TAIL_BYTES;
    loop {
        if let Some(ended) = turn_ended(&tail(file, window)) {
            return ended;
        }
        if window >= length {
            return true;
        }
        window = window.saturating_mul(WIDEN);
    }
}

/// What the newest row that says anything says: a hand-back, a closing text or an interruption ends the turn, a tool
/// call or a new message to the agent does not. None when no whole row of `text` says.
fn turn_ended(text: &str) -> Option<bool> {
    for row in text.lines().rev().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let content = &row["message"]["content"];
        let blocks = content.as_array().map(Vec::as_slice).unwrap_or_default();
        let has = |kind: &str| blocks.iter().any(|block| block["type"] == kind);
        match row["type"].as_str() {
            Some("assistant") => {
                if blocks.iter().any(|block| block["name"] == HANDBACK_TOOL) {
                    return Some(true);
                }
                if has("tool_use") {
                    return Some(false);
                }
                if has("text") {
                    return Some(row["message"]["stop_reason"] != "tool_use");
                }
            }
            // A tool's result belongs to the call before it; any other message starts or interrupts a turn.
            Some("user") if !has("tool_result") => {
                let said = content.as_str().or_else(|| blocks.first().and_then(|block| block["text"].as_str())).unwrap_or("");
                return Some(said.starts_with("[Request interrupted"));
            }
            _ => {}
        }
    }
    None
}
