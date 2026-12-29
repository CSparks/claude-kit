//! The incremental read of a transcript. What was made of it is kept with the file's creation time, the offset read to
//! and the bytes just before it; only what was appended since is parsed, and a file that shrank or was replaced is read
//! from the start. One call at a time reads a file: those that arrive meanwhile wait and take in only what it left, or
//! read alone after [`MOST_WAIT`]. Other files are not waited for.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use kit_base::jsjson;

use super::turns;

/// The first read of a transcript parses all of it, once in the life of the service: this much for 15 MB.
pub const FIRST_READ_BUDGET_MS: u64 = 1_000;
/// Longer than the first read of a large transcript takes.
const MOST_WAIT: Duration = Duration::from_millis(3 * FIRST_READ_BUDGET_MS);
/// A transcript nobody asked about this long is dropped.
pub const IDLE_MS: u64 = 2 * 60 * 60 * 1000;
pub const MOST_TRANSCRIPTS: usize = 48;
const MARK_BYTES: usize = 64;
const PART_BYTES: usize = 256 * 1024;

/// What a reader makes of a transcript, one line at a time.
pub trait FromLines: Default + Clone {
    fn line(&mut self, line: &[u8]);
}

#[derive(Clone, Default)]
struct Position {
    created: Option<SystemTime>,
    /// Just after the last whole line parsed.
    offset: u64,
    mark: Vec<u8>,
}

struct Kept<T> {
    at: Position,
    made: Arc<T>,
    asked: Instant,
}

/// The kept results of one reader, by transcript path.
pub struct Cache<T>(LazyLock<Mutex<HashMap<String, Kept<T>>>>);

/// True when the file still holds what `at` was taken from, and more or the same. It then stands at the offset.
fn goes_on(file: &mut File, len: u64, at: &Position) -> io::Result<bool> {
    if len < at.offset {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(at.offset - at.mark.len() as u64))?;
    let mut mark = vec![0; at.mark.len()];
    file.read_exact(&mut mark)?;
    Ok(mark == at.mark)
}

impl<T: FromLines> Cache<T> {
    pub const fn new() -> Cache<T> {
        Cache(LazyLock::new(Mutex::default))
    }

    fn kept(&self) -> MutexGuard<'_, HashMap<String, Kept<T>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the file holds now, and the bytes this call read, the check of the old part apart. An unterminated last line
    /// that reads as JSON is in the answer and is read again next time, a half line with it: the offset stops after the
    /// last newline.
    pub fn read(&self, path: &str) -> io::Result<(Arc<T>, u64)> {
        let _turn = turns::take(path, MOST_WAIT);
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        let created = meta.created().ok();
        let before = self.kept().get_mut(path).map(|k| {
            k.asked = Instant::now();
            (k.at.clone(), Arc::clone(&k.made))
        });
        let known = match before.filter(|(at, _)| at.created == created) {
            Some((at, made)) => goes_on(&mut file, meta.len(), &at)?.then_some((at, made)),
            None => None,
        };
        let (at, mut made) = match known {
            Some(known) => known,
            None => {
                file.seek(SeekFrom::Start(0))?;
                (Position { created, offset: 0, mark: Vec::new() }, Arc::default())
            }
        };
        // One line in memory at a time: a transcript can be hundreds of megabytes.
        let mut rest = BufReader::with_capacity(PART_BYTES, file);
        let (mut line, mut whole, mut mark) = (Vec::new(), 0, at.mark);
        let mut is_let_go = false;
        let tail = loop {
            line.clear();
            let read = rest.read_until(b'\n', &mut line)?;
            if line.last() != Some(&b'\n') {
                break read;
            }
            if !is_let_go {
                // The kept copy is let go first, so the result is changed in place unless a check still holds it.
                let old = self.kept().remove(path);
                drop(old);
                is_let_go = true;
            }
            whole += read as u64;
            mark.extend_from_slice(&line[line.len().saturating_sub(MARK_BYTES)..]);
            mark.drain(..mark.len().saturating_sub(MARK_BYTES));
            Arc::make_mut(&mut made).line(&line[..line.len() - 1]);
        };
        if whole > 0 || at.offset == 0 {
            self.keep(path, Position { created, offset: at.offset + whole, mark }, Arc::clone(&made));
        }
        if tail > 0 && jsjson::parse(&String::from_utf8_lossy(&line)).is_ok() {
            Arc::make_mut(&mut made).line(&line);
        }
        Ok((made, whole + tail as u64))
    }

    /// A reader that went on without its turn may be behind another; the longer read stays.
    fn keep(&self, path: &str, at: Position, made: Arc<T>) {
        let mut kept = self.kept();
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
        kept.insert(path.to_string(), Kept { at, made, asked: now });
    }
}

impl<T: FromLines> Default for Cache<T> {
    fn default() -> Cache<T> {
        Cache::new()
    }
}
