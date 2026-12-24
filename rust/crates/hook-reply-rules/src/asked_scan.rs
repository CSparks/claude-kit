//! What the maintainer wrote in a session's transcript, and the recording of its questions (hooks/lib/asked-scan.mjs).
//! The record itself is the question store's (hooks/lib/asked-store.mjs): the caller passes its add as `add`.

use serde_json::Value;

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

/// Plain user messages and human queued messages; never tool results, notices, agent reports or hook text.
pub fn human_messages(_entries: &[Value]) -> Vec<HumanMessage> {
    todo!()
}

/// Calls `add` once per question sentence and gives the records it newly made.
pub fn capture_messages<R>(
    _project: &str,
    _session: &str,
    _messages: &[HumanMessage],
    _source: &str,
    _add: &mut dyn FnMut(&NewQuestion) -> Option<R>,
) -> Vec<R> {
    todo!()
}

/// The next scan starts at the transcript's current end.
pub fn skip_to_end(_dir: &str, _session: &str, _file: &str) {
    todo!()
}

/// The records made from the bytes written since the last scan.
pub fn scan_transcript<R>(_scan: &Scan, _now_ms: i64, _add: &mut dyn FnMut(&NewQuestion) -> Option<R>) -> Vec<R> {
    todo!()
}

/// `scan_transcript`, except that a session never scanned skips to the end.
pub fn scan_or_skip<R>(_scan: &Scan, _now_ms: i64, _add: &mut dyn FnMut(&NewQuestion) -> Option<R>) -> Vec<R> {
    todo!()
}
