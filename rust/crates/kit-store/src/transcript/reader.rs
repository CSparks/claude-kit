//! The incremental read. A digest is kept with the file's creation time, the offset read to and the bytes just before
//! it; only what was appended since is parsed, and a file that shrank or was replaced is read from the start. No lock is
//! held while a file is read, so sessions never wait on each other; the checks of one event share one read.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime};

use kit_base::{jsjson, Env};

use super::digest::Digest;

/// The first read of a transcript parses all of it, once in the life of the service: this much for 15 MB.
pub const FIRST_READ_BUDGET_MS: u64 = 1_000;
/// A transcript nobody asked about this long is dropped.
pub const IDLE_MS: u64 = 2 * 60 * 60 * 1000;
pub const MOST_TRANSCRIPTS: usize = 48;
const MARK_BYTES: usize = 64;

#[derive(Clone, Default)]
struct Position {
    created: Option<SystemTime>,
    /// Just after the last whole line parsed.
    offset: u64,
    mark: Vec<u8>,
}

struct Kept {
    at: Position,
    digest: Arc<Digest>,
    asked: Instant,
}

static KEPT: LazyLock<Mutex<HashMap<String, Kept>>> = LazyLock::new(Mutex::default);

fn kept() -> MutexGuard<'static, HashMap<String, Kept>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Reading {
    pub digest: Arc<Digest>,
    /// Bytes this call read, the check of the old part apart.
    pub bytes_read: u64,
}

/// The bytes after `at`, or `None` when the file is no longer the one `at` was taken from.
fn appended(file: &mut File, len: u64, at: &Position) -> io::Result<Option<Vec<u8>>> {
    if len < at.offset {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(at.offset - at.mark.len() as u64))?;
    let mut mark = vec![0; at.mark.len()];
    file.read_exact(&mut mark)?;
    if mark != at.mark {
        return Ok(None);
    }
    let mut rest = Vec::new();
    file.read_to_end(&mut rest)?;
    Ok(Some(rest))
}

/// What the file holds now. An unterminated last line that reads as JSON is in the answer and is read again next time,
/// a half line with it: the offset stops after the last newline.
pub fn read(path: &str) -> io::Result<Reading> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let created = meta.created().ok();
    let before = kept().get_mut(path).map(|k| {
        k.asked = Instant::now();
        (k.at.clone(), Arc::clone(&k.digest))
    });
    let mut known = None;
    if let Some((at, digest)) = before.filter(|(at, _)| at.created == created) {
        if let Some(rest) = appended(&mut file, meta.len(), &at)? {
            known = Some((at, digest, rest));
        }
    }
    let (at, mut digest, rest) = match known {
        Some(found) => found,
        None => {
            let mut all = Vec::with_capacity(meta.len() as usize);
            file.seek(SeekFrom::Start(0))?;
            file.read_to_end(&mut all)?;
            (Position { created, offset: 0, mark: Vec::new() }, Arc::default(), all)
        }
    };
    let whole = rest.iter().rposition(|&b| b == b'\n').map_or(0, |last| last + 1);
    let (lines, tail) = rest.split_at(whole);
    if !lines.is_empty() || at.offset == 0 {
        // The kept copy is let go first, so the digest is changed in place unless a check still holds it.
        let held = kept().remove(path);
        drop(held);
        let grown = Arc::make_mut(&mut digest);
        for line in lines.split(|&b| b == b'\n') {
            grown.push_line(line, true);
        }
        let mut mark = at.mark;
        mark.extend_from_slice(&lines[lines.len().saturating_sub(MARK_BYTES)..]);
        mark.drain(..mark.len().saturating_sub(MARK_BYTES));
        keep(path, Position { created, offset: at.offset + lines.len() as u64, mark }, Arc::clone(&digest));
    }
    if !tail.is_empty() && jsjson::parse(&String::from_utf8_lossy(tail)).is_ok() {
        Arc::make_mut(&mut digest).push_line(tail, true);
    }
    Ok(Reading { digest, bytes_read: rest.len() as u64 })
}

/// Another reader may have gone further meanwhile; the longer read stays.
fn keep(path: &str, at: Position, digest: Arc<Digest>) {
    let mut kept = kept();
    if kept.get(path).is_some_and(|k| k.at.created == at.created && k.at.offset > at.offset) {
        return;
    }
    let now = Instant::now();
    kept.retain(|_, k| now.duration_since(k.asked).as_millis() < u128::from(IDLE_MS));
    while kept.len() >= MOST_TRANSCRIPTS && !kept.contains_key(path) {
        let oldest = kept.iter().min_by_key(|(_, k)| k.asked).map(|(path, _)| path.clone());
        let Some(oldest) = oldest else { break };
        kept.remove(&oldest);
    }
    kept.insert(path.to_string(), Kept { at, digest, asked: now });
}

/// [`read`], once for all the checks of an event. `None` when the file cannot be read, which is not an empty transcript.
pub fn shared(env: &Env, path: &str) -> Option<Arc<Digest>> {
    env.once("transcript", path, |_| read(path).ok().map(|reading| reading.digest))
}
