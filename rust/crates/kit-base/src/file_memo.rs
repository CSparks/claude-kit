//! A value worked out from one file and kept while the file stays the same. For what outlives an event: it belongs to the
//! file, never to a session.

use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

const MOST_FILES: usize = 128;
/// A file changed this recently can change again and keep its time and size, so its value is not kept.
const SETTLED: Duration = Duration::from_secs(2);

type Stamp = (SystemTime, u64);

fn stamp_of(file: &str) -> Option<Stamp> {
    let meta = fs::metadata(file).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

pub struct FileMemo<T> {
    kept: LazyLock<Mutex<HashMap<String, (Stamp, Arc<T>)>>>,
}

impl<T> FileMemo<T> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> FileMemo<T> {
        FileMemo { kept: LazyLock::new(Mutex::default) }
    }

    /// The value of `file`, by `make` when the file is new, changed or not there.
    pub fn get(&self, file: &str, make: impl FnOnce() -> T) -> Arc<T> {
        let kept = || self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let before = stamp_of(file);
        if let Some((stamp, value)) = kept().get(file) {
            if Some(*stamp) == before {
                return Arc::clone(value);
            }
        }
        let value = Arc::new(make());
        let settled = |stamp: &Stamp| SystemTime::now().duration_since(stamp.0).is_ok_and(|age| age >= SETTLED);
        if let Some(stamp) = before.filter(|stamp| settled(stamp) && stamp_of(file).as_ref() == Some(stamp)) {
            let mut kept = kept();
            if kept.len() >= MOST_FILES {
                kept.clear();
            }
            kept.insert(file.to_string(), (stamp, Arc::clone(&value)));
        }
        value
    }
}

/// The text of a file, `None` when it cannot be read. Read once per event, and again only after it changed.
pub fn shared_text(file: &str, env: &crate::Env) -> Option<Arc<str>> {
    static TEXTS: FileMemo<Option<Arc<str>>> = FileMemo::new();
    let read = || fs::read(file).ok().map(|bytes| Arc::from(String::from_utf8_lossy(&bytes).as_ref()));
    env.once("file_text", file, |_| TEXTS.get(file, read).as_ref().clone())
}
