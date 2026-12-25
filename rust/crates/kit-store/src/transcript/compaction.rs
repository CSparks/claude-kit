//! Whether an agent has read a file since its context was last compacted. The transcript is walked from its end to the
//! newest boundary. One with no boundary is walked whole once in the life of the service, then only what was appended.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{LazyLock, Mutex, PoisonError};

use kit_base::jsjson;
use regex::bytes::Regex;
use serde_json::Value;

const PART_BYTES: u64 = 256 * 1024;
const MOST_PART_BYTES: u64 = 4 * 1024 * 1024;

/// A line without either word decides nothing and is not parsed. A quoted one inside a text is escaped, so it does not
/// match.
static DECIDES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""compact_boundary"|"name": ?"Read""#).expect("fixed pattern"));

/// `Some(true)` for a compaction boundary, `Some(false)` for a Read of the wanted file.
fn decides(line: &[u8], is_wanted: &dyn Fn(&str) -> bool) -> Option<bool> {
    let value = jsjson::parse(&String::from_utf8_lossy(line)).ok()?;
    let text = |of: &Value, key: &str| of.get(key).and_then(Value::as_str).map(str::to_string);
    if text(&value, "type").as_deref() == Some("system") && text(&value, "subtype").as_deref() == Some("compact_boundary") {
        return Some(true);
    }
    let blocks = value.get("message").and_then(|m| m.get("content")).and_then(Value::as_array)?;
    blocks
        .iter()
        .filter(|block| text(block, "type").as_deref() == Some("tool_use") && text(block, "name").as_deref() == Some("Read"))
        .filter_map(|block| text(block.get("input")?, "file_path"))
        .any(|path| is_wanted(&path))
        .then_some(false)
}

/// The answer of the newest line of `lines`, which holds whole lines, that decides. Only the lines the search hits
/// are cut out.
fn newest(lines: &[u8], is_wanted: &dyn Fn(&str) -> bool) -> Option<bool> {
    let hits: Vec<usize> = DECIDES.find_iter(lines).map(|hit| hit.start()).collect();
    let mut judged_from = lines.len();
    for hit in hits.into_iter().rev() {
        if hit >= judged_from {
            continue;
        }
        judged_from = lines[..hit].iter().rposition(|byte| *byte == b'\n').map_or(0, |newline| newline + 1);
        let end = lines[hit..].iter().position(|byte| *byte == b'\n').map_or(lines.len(), |newline| hit + newline);
        if let Some(unread) = decides(&lines[judged_from..end], is_wanted) {
            return Some(unread);
        }
    }
    None
}

/// By transcript: the length up to which a walk found no boundary.
static NO_BOUNDARY: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Mutex::default);

/// True when the transcript at `path` holds a compaction and no Read of a wanted file after the newest one.
pub fn unread_since_compaction(path: &str, is_wanted: &dyn Fn(&str) -> bool) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let known = || NO_BOUNDARY.lock().unwrap_or_else(PoisonError::into_inner);
    // A shorter file was rewritten, so nothing is known of it.
    let floor = known().get(path).copied().filter(|&clear| clear <= len).unwrap_or(0);
    let mut at = len;
    let mut size = PART_BYTES;
    // The start of the earliest line reached, whose head is in the part before.
    let mut carry: Vec<u8> = Vec::new();
    while at > floor {
        let read = size.min(at - floor);
        at -= read;
        // Growing parts, so a line of many megabytes is not copied once for every small one.
        size = (size * 2).min(MOST_PART_BYTES);
        file.seek(SeekFrom::Start(at))?;
        let mut part = vec![0; read as usize];
        file.read_exact(&mut part)?;
        let first = part.iter().position(|byte| *byte == b'\n');
        part.append(&mut carry);
        let Some(first) = first else {
            carry = part;
            continue;
        };
        if let Some(unread) = newest(&part[first + 1..], is_wanted) {
            return Ok(unread);
        }
        part.truncate(first);
        carry = part;
    }
    if let Some(unread) = newest(&carry, is_wanted) {
        return Ok(unread);
    }
    // A boundary line still being written ends after this length, so the next walk reaches it.
    file.seek(SeekFrom::Start(len.saturating_sub(1)))?;
    let mut last = [0];
    if len > 0 && file.read_exact(&mut last).is_ok() && last == *b"\n" {
        known().insert(path.to_string(), len);
    }
    Ok(false)
}
