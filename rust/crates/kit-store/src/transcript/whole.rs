//! A transcript taken whole: every check that asks during one event gets the same text and the same parsed rows, dropped
//! when the event ends. For a session's own growing transcript use [`super::shared`], which keeps no raw text.

use std::fs;
use std::sync::Arc;

use kit_base::{jstext, Env};
use serde::Deserialize;
use serde_json::Value;

/// A larger transcript is not parsed.
const MAX_PARSED_BYTES: usize = 64 * 1024 * 1024;

/// The text of the transcript, `None` when it cannot be read.
pub fn whole_text(path: &str, env: &Env) -> Option<Arc<String>> {
    env.once("transcript-text", path, |_| {
        let bytes = fs::read(path).ok()?;
        Some(Arc::new(String::from_utf8(bytes).unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())))
    })
}

/// What the readers use of one line. The rest, `toolUseResult` above all, is a second copy of a result and is skipped.
#[derive(Debug, Deserialize)]
pub struct WholeRow {
    #[serde(rename = "type")]
    kind: Option<Value>,
    timestamp: Option<Value>,
    pub uuid: Option<Value>,
    pub message: Option<Value>,
}

impl WholeRow {
    pub fn kind(&self) -> Option<&str> {
        self.kind.as_ref().and_then(Value::as_str)
    }

    pub fn timestamp(&self) -> Option<&str> {
        self.timestamp.as_ref().and_then(Value::as_str)
    }
}

/// One thread parses this much in a few milliseconds; a longer transcript is shared out.
const PART_BYTES: usize = 4 * 1024 * 1024;
const MAX_PARTS: usize = 6;

fn rows_of(text: &str) -> impl Iterator<Item = WholeRow> + '_ {
    text.split('\n').filter(|line| !jstext::trim(line).is_empty()).filter_map(|line| serde_json::from_str(line).ok())
}

/// `text` in at most `parts` pieces of whole lines, in order.
fn pieces(text: &str, parts: usize) -> Vec<&str> {
    let size = text.len().div_ceil(parts.max(1));
    let (mut rest, mut found) = (text, Vec::new());
    while rest.len() > size {
        let Some(end) = rest.as_bytes()[size..].iter().position(|byte| *byte == b'\n') else { break };
        let (piece, after) = rest.split_at(size + end + 1);
        found.push(piece);
        rest = after;
    }
    found.push(rest);
    found
}

fn parse(text: &str) -> Vec<WholeRow> {
    let parts = text.len().div_ceil(PART_BYTES).min(MAX_PARTS);
    if parts < 2 {
        return rows_of(text).collect();
    }
    std::thread::scope(|scope| {
        let running: Vec<_> = pieces(text, parts).into_iter().map(|piece| scope.spawn(move || rows_of(piece).collect::<Vec<_>>())).collect();
        running.into_iter().flat_map(|part| part.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

/// Each line that is a JSON object, `None` when the transcript cannot be read or is too large.
pub fn whole_rows(path: &str, env: &Env) -> Option<Arc<Vec<WholeRow>>> {
    // Asked of the file first, so a transcript too large to parse is not read either.
    fs::metadata(path).ok().filter(|meta| meta.len() <= MAX_PARSED_BYTES as u64)?;
    let text = whole_text(path, env)?;
    Some(env.once("transcript-rows", path, |_| Arc::new(parse(&text))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transcript_parsed_in_parts_keeps_every_line_in_order() {
        let filler = "x".repeat(900);
        let text: String = (0..12_000).map(|n| format!("{{\"uuid\":{n},\"message\":\"{filler}\"}}\n")).collect();
        assert!(text.len() > 2 * PART_BYTES);
        let parts = pieces(&text, 3);
        assert!(parts.len() > 1 && parts.concat() == text && parts[..parts.len() - 1].iter().all(|piece| piece.ends_with('\n')));
        let numbers: Vec<i64> = parse(&text).iter().filter_map(|row| row.uuid.as_ref()?.as_i64()).collect();
        assert_eq!(numbers, (0..12_000).collect::<Vec<_>>());
    }

    #[test]
    fn one_event_reads_a_transcript_once_and_the_next_reads_it_again() {
        let file = std::env::temp_dir().join(format!("kit-whole-transcript-{}.jsonl", std::process::id()));
        let path = file.to_string_lossy().into_owned();
        fs::write(&file, "{\"uuid\":1,\"type\":\"user\",\"toolUseResult\":{}}\nnot json\n\nnull\n{\"uuid\":2,\"type\":null}\n").expect("written");
        let env = Env::from_process();
        let event = env.for_event();
        let first = whole_rows(&path, &event).expect("readable");
        let seen: Vec<_> = first.iter().map(|row| (row.uuid.as_ref().and_then(Value::as_i64), row.kind())).collect();
        assert_eq!(seen, [(Some(1), Some("user")), (Some(2), None)]);

        fs::write(&file, "{\"uuid\":3}\n").expect("written");
        assert!(Arc::ptr_eq(&first, &whole_rows(&path, &event).expect("kept")), "the event parsed it again");
        assert_eq!(whole_rows(&path, &env.for_event()).expect("readable").len(), 1);

        fs::remove_file(&file).expect("removed");
        assert!(whole_rows(&path, &env.for_event()).is_none());
    }
}
