//! The edits a writer sent to a crate that never landed, read from the end of its transcript: refused by a gate, or
//! dropped because a message arrived first. No hook sees a dropped call, so only the transcript holds it.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use kit_store::tickets::js_text::date_parse;
use serde_json::Value;

const TAIL_BYTES: u64 = 512 * 1024;
/// What a result that never ran, or was refused, says. A mismatched edit is the writer's to see at once and is not one.
const DID_NOT_RUN: [&str; 3] = ["has not run", "BLOCKED", "doesn't want to proceed"];

#[derive(Default)]
pub(crate) struct Unlanded {
    /// Relative to the crate, in the order first refused.
    pub files: Vec<String>,
    /// The time of the newest refusal among them.
    pub latest: String,
}

pub(crate) fn tail(path: &str) -> String {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = File::open(path)?;
        let from = file.metadata()?.len().saturating_sub(TAIL_BYTES);
        file.seek(SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    read().map_or_else(|_| String::new(), |bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

/// The unlanded edits under `crate_dir` refused since `from_ms`. A file edited again afterwards, landed or still waiting,
/// is taken as sent again.
pub(crate) fn of(transcript: &str, crate_dir: &str, from_ms: i64) -> Unlanded {
    let inside = format!("{}/", crate_dir.replace('\\', "/").to_lowercase());
    let mut sent: HashMap<String, String> = HashMap::new();
    let mut lost: Vec<(String, String)> = Vec::new();
    for line in tail(transcript).lines() {
        let Ok(row) = serde_json::from_str::<Value>(line) else { continue };
        let at = text(&row["timestamp"]);
        for block in row["message"]["content"].as_array().into_iter().flatten() {
            if block["type"] == "tool_use" && matches!(text(&block["name"]), "Edit" | "Write") {
                let file = text(&block["input"]["file_path"]).replace('\\', "/");
                if file.to_lowercase().starts_with(&inside) {
                    let file = file[inside.len()..].to_string();
                    lost.retain(|(known, _)| *known != file);
                    sent.insert(text(&block["id"]).to_string(), file);
                }
            } else if block["type"] == "tool_result" && block["is_error"] == true {
                let Some(file) = sent.get(text(&block["tool_use_id"])) else { continue };
                let said = block["content"].to_string();
                let recent = date_parse(at).is_some_and(|at| at >= from_ms);
                if recent && DID_NOT_RUN.iter().any(|mark| said.contains(mark)) && !lost.iter().any(|(known, _)| known == file) {
                    lost.push((file.clone(), at.to_string()));
                }
            }
        }
    }
    let latest = lost.iter().map(|(_, at)| at.clone()).max().unwrap_or_default();
    Unlanded { files: lost.into_iter().map(|(file, _)| file).collect(), latest }
}
