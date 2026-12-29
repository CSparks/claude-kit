//! What the end of a subagent's transcript says about it: ended or waiting, or owing its next step since a given time.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use kit_base::iso_time::date_parse;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How much of a transcript's end is read, the next size only when a picture or a long report cut the last step off.
const TAILS: [u64; 3] = [64 * 1024, 512 * 1024, 4 * 1024 * 1024];
const SILENT_MS: i64 = 10 * 60_000;
/// A shell call may run its own time limit and this much more, for the hooks around it.
const AROUND_SHELL_MS: i64 = 5 * 60_000;
const SHELLS: [&str; 2] = ["Bash", "PowerShell"];
/// Tools that answer within minutes; a call of any other may rightly stay open for hours.
const BOUNDED: [&str; 8] = ["Bash", "PowerShell", "Read", "Edit", "Write", "NotebookEdit", "Grep", "Glob"];
/// What the harness writes to the agent it stops.
const STOPPED: [&str; 3] = ["[Request interrupted", "your task was stopped", "The user doesn't want to proceed"];
const HANDBACK: &str = "SubagentHandback";
const SHOWN: usize = 80;

/// The step an agent owes: from when, how long it may rightly take, and what it last did.
#[derive(Debug, Deserialize, Serialize)]
pub struct Owed {
    pub since_ms: i64,
    pub ceiling_ms: i64,
    pub last_action: String,
}

struct Use {
    name: String,
    about: String,
    at_ms: i64,
    ceiling_ms: i64,
}

#[derive(Default)]
struct Turn {
    uses: HashMap<String, Use>,
    open: Vec<String>,
    last: Option<(i64, Last)>,
    /// The newest time read: the harness writes some rows with an earlier stamp than the rows before them.
    clock_ms: i64,
}

enum Last {
    Ended,
    Result(String),
    Message,
    Request,
    Reply,
}

/// The last whole lines of a file, from its last `most` bytes.
fn end_of(file: &mut File, most: u64) -> io::Result<String> {
    let from = file.metadata()?.len().saturating_sub(most);
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let whole = if from == 0 { &text[..] } else { text.split_once('\n').map_or("", |(_, rest)| rest) };
    Ok(whole.to_string())
}

fn about(input: &Value) -> String {
    let text = ["command", "file_path", "pattern"].iter().find_map(|key| input[*key].as_str()).unwrap_or("");
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(SHOWN).collect()
}

fn ceiling(name: &str, input: &Value) -> i64 {
    let limit = input["timeout"].as_i64().filter(|_| SHELLS.contains(&name));
    limit.map_or(SILENT_MS, |limit| SILENT_MS.max(limit.saturating_add(AROUND_SHELL_MS)))
}

impl Turn {
    fn reply(&mut self, at_ms: i64, message: &Value) {
        let blocks = message["content"].as_array().map_or(&[][..], Vec::as_slice);
        for block in blocks.iter().filter(|block| block["type"] == "tool_use") {
            let (id, name) = (block["id"].as_str().unwrap_or(""), block["name"].as_str().unwrap_or(""));
            let used = Use { name: name.into(), about: about(&block["input"]), at_ms, ceiling_ms: ceiling(name, &block["input"]) };
            self.uses.insert(id.into(), used);
            self.open.push(id.into());
        }
        let done = matches!(message["stop_reason"].as_str(), Some("end_turn" | "stop_sequence"));
        self.last = Some((at_ms, if done { Last::Ended } else { Last::Reply }));
    }

    fn told(&mut self, at_ms: i64, message: &Value) {
        let content = &message["content"];
        let blocks = content.as_array().map_or(&[][..], Vec::as_slice);
        let stopped = |value: &Value| STOPPED.iter().any(|mark| value.to_string().contains(mark));
        let mut results = blocks.iter().filter(|block| block["type"] == "tool_result").peekable();
        if results.peek().is_none() {
            // A new message starts a turn: the calls before it are no longer awaited.
            self.open.clear();
            self.last = Some((at_ms, if stopped(content) { Last::Ended } else { Last::Message }));
            return;
        }
        for result in results {
            let id = result["tool_use_id"].as_str().unwrap_or("").to_string();
            self.open.retain(|open| *open != id);
            let handed_back = self.uses.get(&id).is_some_and(|used| used.name == HANDBACK) && result["is_error"] != true;
            let over = handed_back || (result["is_error"] == true && stopped(&result["content"]));
            self.last = Some((at_ms, if over { Last::Ended } else { Last::Result(id) }));
        }
    }

    fn row(&mut self, row: &Value) {
        let Some(stamped) = row["timestamp"].as_str().and_then(|text| date_parse(text, 0)) else { return };
        let kind = row["type"].as_str();
        if matches!(kind, Some("assistant" | "user" | "api-request")) {
            self.clock_ms = self.clock_ms.max(stamped);
        }
        let at_ms = self.clock_ms;
        match kind {
            Some("assistant") => self.reply(at_ms, &row["message"]),
            Some("user") => self.told(at_ms, &row["message"]),
            Some("api-request") if !matches!(self.last, Some((_, Last::Ended))) => self.last = Some((at_ms, Last::Request)),
            _ => {}
        }
    }

    /// No step was read, or a result whose call was not: the call says whether the agent handed back.
    fn cut_off(&self) -> bool {
        match &self.last {
            None => true,
            Some((_, Last::Result(id))) => !self.uses.contains_key(id),
            Some(_) => false,
        }
    }

    fn owed(&self) -> Option<Owed> {
        let open: Vec<&Use> = self.open.iter().filter_map(|id| self.uses.get(id)).collect();
        if let Some(first) = open.first() {
            if open.iter().any(|used| !BOUNDED.contains(&used.name.as_str())) {
                return None;
            }
            let ceiling_ms = open.iter().map(|used| used.ceiling_ms).max().unwrap_or(SILENT_MS);
            let last_action = format!("{} call with no result: {}", first.name, first.about);
            return Some(Owed { since_ms: first.at_ms, ceiling_ms, last_action });
        }
        let (since_ms, last) = self.last.as_ref()?;
        let last_action = match last {
            Last::Ended => return None,
            Last::Result(id) => {
                let used = self.uses.get(id);
                let call = used.map_or_else(|| "a call".to_string(), |used| format!("{} ({})", used.name, used.about));
                format!("the result of {call} arrived and nothing followed")
            }
            Last::Message => "a message to it got no reply".to_string(),
            Last::Request => "a request to the model got no answer".to_string(),
            Last::Reply => "its reply stopped half way".to_string(),
        };
        Some(Owed { since_ms: *since_ms, ceiling_ms: SILENT_MS, last_action })
    }
}

fn turn_of(end: &str) -> Turn {
    let mut turn = Turn::default();
    for row in end.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        turn.row(&row);
    }
    turn
}

/// What the agent of the transcript at `path` owes; `None` once it has ended and while it waits on a tool that may run
/// for hours.
pub fn owed(path: &Path) -> Option<Owed> {
    let mut file = File::open(path).ok()?;
    let mut turn = Turn::default();
    for most in TAILS {
        turn = turn_of(&end_of(&mut file, most).ok()?);
        if !turn.cut_off() {
            break;
        }
    }
    turn.owed()
}
