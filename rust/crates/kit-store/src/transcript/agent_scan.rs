//! What the checks at a subagent's stop use of its transcript: the hook refusals, the reports, the hand-back contract,
//! the finish notices and the background shells. Read once and then only from where the last read ended.

use std::sync::Arc;

use kit_base::{jsjson, jstext, Env};
use serde_json::Value;

use super::kept::{Cache, FromLines};
use super::refusal::{is_refusal, names_block, result_text};
use crate::questions::orphan_shells::ShellCommands;

pub const HANDBACK_TOOL: &str = "SubagentHandback";
pub const FINISH_NOTICE: &str = "<task-notification>";
/// The notice as a raw line holds it, however a writer escaped its brackets.
const FINISH_NOTICE_NAME: &str = "task-notification";
const REFUSAL_MARKS: [&str; 2] = ["hook error", "tool_use_error"];
/// What a result reporting a background task holds: the harness's field, or the id in its text.
const TASK_MARKS: [&str; 2] = ["backgroundTaskId", "ID:"];
const ASSISTANT_MARK: &str = "\"assistant\"";
/// An assistant row, and a shell call in a row that names no type.
const SAID_MARKS: [&str; 2] = [ASSISTANT_MARK, "\"Bash\""];

#[derive(Clone, Default)]
pub struct AgentScan {
    /// The text of each kit hook refusal, oldest first.
    pub refusals: Vec<String>,
    /// Every hand-back message, oldest first.
    pub handbacks: Vec<String>,
    /// The last assistant text.
    pub last_text: Option<String>,
    /// The later of the last hand-back message and the last text.
    pub report: String,
    /// A user row names the hand-back tool.
    pub is_contracted: bool,
    /// The user rows that hold a finish notice.
    pub notices: Vec<String>,
    pub shells: ShellCommands,
}

fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn content_of(row: &Value) -> &[Value] {
    row.pointer("/message/content").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn user_text(row: &Value) -> String {
    match row.pointer("/message/content").and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => content_of(row).iter().map(|block| text_of(block, "text")).collect::<Vec<_>>().join("\n"),
    }
}

impl AgentScan {
    fn said(&mut self, row: &Value) {
        for block in content_of(row) {
            if text_of(block, "type") == "tool_use" && text_of(block, "name") == HANDBACK_TOOL {
                self.report = block.pointer("/input/message").and_then(Value::as_str).unwrap_or("").to_string();
                self.handbacks.push(self.report.clone());
            } else if text_of(block, "type") == "text" && !jstext::trim(text_of(block, "text")).is_empty() {
                self.report = text_of(block, "text").to_string();
                self.last_text = Some(self.report.clone());
            }
        }
    }

    fn refused(&mut self, row: &Value) {
        let results = content_of(row).iter().filter(|block| text_of(block, "type") == "tool_result" && is_refusal(row, block));
        self.refusals.extend(results.map(result_text).filter(|text| names_block(text)));
    }
}

impl FromLines for AgentScan {
    fn line(&mut self, line: &[u8]) {
        let line = String::from_utf8_lossy(line);
        let holds = |marks: &[&str]| marks.iter().any(|mark| line.contains(mark));
        let refusal = holds(&REFUSAL_MARKS);
        if !(refusal || holds(&SAID_MARKS) || holds(&[HANDBACK_TOOL, FINISH_NOTICE_NAME]) || holds(&TASK_MARKS)) {
            return;
        }
        let Ok(row) = jsjson::parse(&line) else { return };
        if refusal {
            self.refused(&row);
        }
        self.shells.push(&row);
        match text_of(&row, "type") {
            "assistant" => self.said(&row),
            "user" if holds(&[HANDBACK_TOOL, FINISH_NOTICE_NAME]) => {
                let text = user_text(&row);
                self.is_contracted |= text.contains(HANDBACK_TOOL);
                if text.contains(FINISH_NOTICE) {
                    self.notices.push(text);
                }
            }
            _ => {}
        }
    }
}

static SCANS: Cache<AgentScan> = Cache::new();

/// The transcript as it stands now; `None` when it cannot be read.
pub fn agent_scan(path: &str) -> Option<Arc<AgentScan>> {
    SCANS.read(path).ok().map(|(scan, _)| scan)
}

/// [`agent_scan`], once for all the checks of an event.
pub fn shared_scan(env: &Env, path: &str) -> Option<Arc<AgentScan>> {
    env.once("agent-scan", path, |_| agent_scan(path))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn a_grown_transcript_is_read_only_from_where_the_last_read_ended() {
        let file = std::env::temp_dir().join(format!("kit-agent-scan-{}.jsonl", std::process::id()));
        let path = file.to_string_lossy().into_owned();
        let asked = r#"{"type":"user","message":{"content":"Deliver by SubagentHandback."}}"#;
        let started = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"sleep 1","run_in_background":true}},{"type":"text","text":"waiting"}]}}"#;
        let result = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"running with ID: ab12"}]}}"#;
        std::fs::write(&file, format!("{asked}\n{started}\n{result}\n")).expect("written");
        let (first, read) = SCANS.read(&path).expect("readable");
        assert_eq!(read, std::fs::metadata(&file).expect("there").len());
        assert!(first.is_contracted && first.report == "waiting" && first.shells.by_task.contains_key("ab12"));

        let handback = concat!(r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"SubagentHandback","input":{"message":"done"}}]}}"#, "\n");
        std::fs::OpenOptions::new().append(true).open(&file).expect("open").write_all(handback.as_bytes()).expect("appended");
        let (second, read) = SCANS.read(&path).expect("readable");
        assert_eq!(read, handback.len() as u64);
        assert_eq!((second.report.as_str(), second.handbacks.len(), second.last_text.as_deref()), ("done", 1, Some("waiting")));
        std::fs::remove_file(&file).expect("removed");
    }
}
