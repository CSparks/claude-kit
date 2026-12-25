//! What the maintainer wrote in a session's transcript, and the recording of its questions (hooks/lib/asked-scan.mjs):
//! the transcript is read for new bytes, so a message typed while a turn runs is found too. The record itself is the
//! question store's (`asked_store`): the caller passes its add as `add`.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};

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

/// Records one question: the record it made, `None` for one already held (`asked_store::add_question`).
pub type Add<'a, R> = dyn FnMut(&NewQuestion) -> io::Result<Option<R>> + 'a;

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

/// What a capture newly recorded, and the failure that ended it early.
#[derive(Debug)]
pub struct Captured<R> {
    pub made: Vec<R>,
    pub error: Option<io::Error>,
}

impl<R> Default for Captured<R> {
    fn default() -> Self {
        Captured { made: Vec::new(), error: None }
    }
}

/// Calls `add` once per question sentence, up to the first that fails.
pub fn capture_messages<R>(
    project: &str,
    session: &str,
    messages: &[HumanMessage],
    source: &str,
    add: &mut Add<R>,
) -> Captured<R> {
    let mut captured = Captured::default();
    for message in messages {
        // The harness writes its times with a zone.
        let at = message.at.as_deref().and_then(|at| date_parse(at, 0)).map(iso_string);
        for words in questions_in(&message.text) {
            let question = NewQuestion { project, session, words: &words, message: &message.text, at: at.clone(), source };
            match add(&question) {
                Ok(record) => captured.made.extend(record),
                Err(error) => {
                    captured.error = Some(error);
                    return captured;
                }
            }
        }
    }
    captured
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

/// An offset lies just after a line. Where it does not, the file was written anew since.
fn after_a_line(file: &str, offset: u64) -> bool {
    let mut before = [0];
    let read = |mut handle: File| handle.seek(SeekFrom::Start(offset - 1)).and_then(|_| handle.read_exact(&mut before));
    offset == 0 || (File::open(file).and_then(read).is_ok() && before == *b"\n")
}

/// Records from the bytes written since the last scan. The offset moves only when every question was recorded and
/// only when it changes, so a failed `add` reads its message again. A file written anew is read as a new session's.
pub fn scan_transcript<R>(scan: &Scan, now_ms: i64, add: &mut Add<R>) -> Captured<R> {
    let Ok(size) = fs::metadata(scan.file).map(|meta| meta.len()) else {
        return Captured::default();
    };
    let saved = read_offset(scan.dir, scan.session).filter(|&offset| offset > size || after_a_line(scan.file, offset));
    let start = saved.unwrap_or_else(|| size.saturating_sub(FIRST_WINDOW_BYTES));
    let start = if start > size { 0 } else { start };
    let Ok(bytes) = read_from(scan.file, start) else {
        return Captured::default();
    };
    let end = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1);
    let entries: Vec<Value> =
        String::from_utf8_lossy(&bytes[..end]).split('\n').filter_map(|line| jsjson::parse(line).ok()).collect();
    let mut messages = human_messages(&entries);
    if saved.is_none() {
        messages.retain(|m| m.at.as_deref().and_then(|at| date_parse(at, 0)).is_some_and(|at| now_ms - at <= FIRST_WINDOW_MS));
    }
    let mut captured = capture_messages(scan.project, scan.session, &messages, TRANSCRIPT_SOURCE, add);
    let next = start + end as u64;
    if captured.error.is_none() && saved != Some(next) {
        captured.error = write_offset(scan.dir, scan.session, next).err();
    }
    captured
}

/// `scan_transcript`, except that a session never scanned skips to the end: its history is not recorded.
pub fn scan_or_skip<R>(scan: &Scan, now_ms: i64, add: &mut Add<R>) -> Captured<R> {
    if read_offset(scan.dir, scan.session).is_none() {
        skip_to_end(scan.dir, scan.session, scan.file);
        return Captured::default();
    }
    scan_transcript(scan, now_ms, add)
}
