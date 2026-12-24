//! What the maintainer wrote in a session's transcript, and the recording of its questions (hooks/lib/asked-scan.mjs):
//! the transcript is read for new bytes, so a message typed while a turn runs is found too. The record itself is the
//! question store's (hooks/lib/asked-store.mjs): the caller passes its add as `add`.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};

use kit_base::iso_time::{date_parse, iso_string};
use kit_base::jspath::{self, Style};
use kit_base::{jsjson, jstext};
use kit_store::dispatch::harness_frames::{from_elsewhere, own_words};
use kit_store::dispatch::turn_text::harness_text;
use serde_json::{json, Value};

use crate::asked_detect::questions_in;
use crate::js::pattern;
use crate::turn_transcript::{content_of, is_tool_result, typed_text};

const FIRST_WINDOW_BYTES: u64 = 512 * 1024;
const FIRST_WINDOW_MS: i64 = 10 * 60 * 1000;
const STATE_DIR: &str = "scan-state";
const TRANSCRIPT_SOURCE: &str = "transcript";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HumanMessage {
    pub text: String,
    /// The entry's timestamp as written.
    pub at: Option<String>,
}

/// One question sentence to record: the arguments of `addQuestion`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewQuestion<'a> {
    pub project: &'a str,
    pub session: &'a str,
    pub words: &'a str,
    pub message: &'a str,
    /// The message's time in ISO form, when it has a readable one.
    pub at: Option<String>,
    pub source: &'a str,
}

/// The transcript to read and whose it is. `dir` is the question store's folder, which also holds the scan offsets.
#[derive(Clone, Copy, Debug)]
pub struct Scan<'a> {
    pub dir: &'a str,
    pub file: &'a str,
    pub session: &'a str,
    pub project: &'a str,
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// A text the maintainer typed, cut of what the harness wrapped; `None` when nothing of his is left.
fn written(raw: &str) -> Option<String> {
    let text = own_words(raw);
    let system = pattern!(r"(?i)^\s*(?:<command-\w+|<bash-\w+|\[Request interrupted)");
    (!text.is_empty() && !harness_text(&text) && !system.is_match(&text)).then_some(text)
}

fn human_message(entry: &Value) -> Option<HumanMessage> {
    let kind = entry.get("type").and_then(Value::as_str);
    let stamp = |v: Option<&Value>| v.and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    let content = content_of(entry);
    let plain = kind == Some("user")
        && !["isMeta", "isCompactSummary", "isSidechain"].iter().any(|key| truthy(entry.get(*key)))
        && !from_elsewhere(entry)
        && !is_tool_result(content);
    if plain {
        return Some(HumanMessage { text: written(&typed_text(content))?, at: stamp(entry.get("timestamp")) });
    }
    let attachment = entry.get("attachment").filter(|a| {
        kind == Some("attachment")
            && a.get("type").and_then(Value::as_str) == Some("queued_command")
            && a.get("origin").and_then(|o| o.get("kind")).and_then(Value::as_str) == Some("human")
    })?;
    let text = written(attachment.get("prompt").and_then(Value::as_str).unwrap_or(""))?;
    Some(HumanMessage { text, at: stamp(attachment.get("timestamp")).or_else(|| stamp(entry.get("timestamp"))) })
}

/// Plain user messages and human queued messages; never tool results, notices, agent reports or hook text.
pub fn human_messages(entries: &[Value]) -> Vec<HumanMessage> {
    entries.iter().filter_map(human_message).collect()
}

/// Calls `add` once per question sentence and gives the records it newly made.
pub fn capture_messages<R>(
    project: &str,
    session: &str,
    messages: &[HumanMessage],
    source: &str,
    add: &mut dyn FnMut(&NewQuestion) -> Option<R>,
) -> Vec<R> {
    let mut made = Vec::new();
    for message in messages {
        // The harness writes its times with a zone.
        let at = message.at.as_deref().and_then(|at| date_parse(at, 0)).map(iso_string);
        for words in questions_in(&message.text) {
            let question = NewQuestion { project, session, words: &words, message: &message.text, at: at.clone(), source };
            made.extend(add(&question));
        }
    }
    made
}

fn state_path(dir: &str, session: &str) -> String {
    let safe: String = session
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "_.-".contains(c) { c.to_string() } else { "_".repeat(c.len_utf16()) })
        .collect();
    jspath::join(Style::native(), &[dir, STATE_DIR, &format!("{safe}.json")])
}

/// The saved offset; `None` for a session never scanned.
fn read_offset(dir: &str, session: &str) -> Option<u64> {
    let bytes = fs::read(state_path(dir, session)).ok()?;
    jsjson::parse(&String::from_utf8_lossy(&bytes)).ok()?.get("offset")?.as_u64()
}

fn write_offset(dir: &str, session: &str, offset: u64) -> std::io::Result<()> {
    fs::create_dir_all(jspath::join(Style::native(), &[dir, STATE_DIR]))?;
    fs::write(state_path(dir, session), jstext::to_json(&json!({ "offset": offset })))
}

/// The next scan starts at the transcript's current end.
pub fn skip_to_end(dir: &str, session: &str, file: &str) {
    // A failure leaves the next scan to read its first window.
    let _ = fs::metadata(file).and_then(|meta| write_offset(dir, session, meta.len()));
}

fn read_from(file: &str, start: u64) -> std::io::Result<Vec<u8>> {
    let mut handle = File::open(file)?;
    handle.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    handle.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The records made from the bytes written since the last scan.
pub fn scan_transcript<R>(scan: &Scan, now_ms: i64, add: &mut dyn FnMut(&NewQuestion) -> Option<R>) -> Vec<R> {
    let Ok(size) = fs::metadata(scan.file).map(|meta| meta.len()) else {
        return Vec::new();
    };
    let saved = read_offset(scan.dir, scan.session);
    let first = saved.is_none();
    let start = saved.unwrap_or_else(|| size.saturating_sub(FIRST_WINDOW_BYTES));
    let start = if start > size { 0 } else { start };
    let Ok(bytes) = read_from(scan.file, start) else {
        return Vec::new();
    };
    let end = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1);
    let entries: Vec<Value> =
        String::from_utf8_lossy(&bytes[..end]).split('\n').filter_map(|line| jsjson::parse(line).ok()).collect();
    if write_offset(scan.dir, scan.session, start + end as u64).is_err() {
        return Vec::new();
    }
    let mut messages = human_messages(&entries);
    if first {
        messages.retain(|m| m.at.as_deref().and_then(|at| date_parse(at, 0)).is_some_and(|at| now_ms - at <= FIRST_WINDOW_MS));
    }
    capture_messages(scan.project, scan.session, &messages, TRANSCRIPT_SOURCE, add)
}

/// `scan_transcript`, except that a session never scanned skips to the end: its history is not recorded.
pub fn scan_or_skip<R>(scan: &Scan, now_ms: i64, add: &mut dyn FnMut(&NewQuestion) -> Option<R>) -> Vec<R> {
    if read_offset(scan.dir, scan.session).is_none() {
        skip_to_end(scan.dir, scan.session, scan.file);
        return Vec::new();
    }
    scan_transcript(scan, now_ms, add)
}
