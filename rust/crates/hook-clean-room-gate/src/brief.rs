//! Whether an agent's brief asks for a clean room. The brief is the first `user` row of its transcript that the harness
//! did not add; rows before it (attachments, notices) are not read for the tag.

use std::io::{BufRead, BufReader};

use kit_base::local_files;
use kit_store::tickets::gate_tokens::CLEAN_ROOM;
use serde_json::Value;

/// Rows looked through for the brief before giving up.
const HEAD_ROWS: usize = 40;

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// False when the transcript cannot be read.
pub fn is_clean_room(transcript: &str) -> bool {
    let Ok(file) = local_files::open(transcript) else { return false };
    BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .take(HEAD_ROWS)
        .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
        .find(|row| row["type"] == "user" && row["isMeta"] != true)
        .is_some_and(|row| CLEAN_ROOM.is_in(&text_of(&row["message"]["content"])))
}
