//! A value worked out from one file and kept while the file stays the same. For what outlives an event: it belongs to the
//! file, never to a session.

use std::collections::HashMap;
use std::convert::Infallible;
use std::fs;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

const MOST_FILES: usize = 128;
/// A file changed this recently can change again and keep its time and size, so its value is not kept.
const SETTLED: Duration = Duration::from_secs(2);

/// When a file was last written, and how long it is.
pub type Stamp = (SystemTime, u64);

/// The stamp of metadata already at hand, as a folder listing carries for each of its files.
pub fn stamp_from(meta: &fs::Metadata) -> Option<Stamp> {
    Some((meta.modified().ok()?, meta.len()))
}

fn stamp_of(file: &str) -> Option<Stamp> {
    stamp_from(&fs::metadata(file).ok()?)
}

pub struct FileMemo<T> {
    kept: LazyLock<Mutex<HashMap<String, (Stamp, Arc<T>)>>>,
    most: usize,
}

impl<T> FileMemo<T> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> FileMemo<T> {
        FileMemo::holding(MOST_FILES)
    }

    /// A memo for `most` files, for a small value asked of every file of a tree.
    pub const fn holding(most: usize) -> FileMemo<T> {
        FileMemo { kept: LazyLock::new(Mutex::default), most }
    }

    /// The value of `file`, by `make` when the file is new, changed or not there. Whatever `make` gives is kept: where the
    /// file may be there and yet not be read, as in the moment another program writes it, use [`FileMemo::try_get`].
    pub fn get(&self, file: &str, make: impl FnOnce() -> T) -> Arc<T> {
        match self.try_get(file, || Ok::<T, Infallible>(make())) {
            Ok(value) => value,
            Err(never) => match never {},
        }
    }

    /// The same for a `make` that can fail. A failure is not kept: the next event tries again.
    pub fn try_get<E>(&self, file: &str, make: impl FnOnce() -> Result<T, E>) -> Result<Arc<T>, E> {
        self.try_get_at(file, stamp_of(file), make)
    }

    /// The same for a caller that already has the stamp of `file` as it stands, so that a kept value costs no call on
    /// the file.
    pub fn try_get_at<E>(&self, file: &str, before: Option<Stamp>, make: impl FnOnce() -> Result<T, E>) -> Result<Arc<T>, E> {
        let kept = || self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((stamp, value)) = kept().get(file) {
            if Some(*stamp) == before {
                return Ok(Arc::clone(value));
            }
        }
        let value = Arc::new(make()?);
        let settled = |stamp: &Stamp| SystemTime::now().duration_since(stamp.0).is_ok_and(|age| age >= SETTLED);
        if let Some(stamp) = before.filter(|stamp| settled(stamp) && stamp_of(file).as_ref() == Some(stamp)) {
            let mut kept = kept();
            if kept.len() >= self.most {
                kept.clear();
            }
            kept.insert(file.to_string(), (stamp, Arc::clone(&value)));
        }
        Ok(value)
    }
}

/// The text of a file, `None` when it cannot be read. Read once per event, and again only after it changed.
pub fn shared_text(file: &str, env: &crate::Env) -> Option<Arc<str>> {
    static TEXTS: FileMemo<Arc<str>> = FileMemo::new();
    let read = || fs::read(file).map(|bytes| Arc::from(String::from_utf8_lossy(&bytes).as_ref()));
    env.once("file_text", file, |_| TEXTS.try_get(file, read).ok().map(|text| text.as_ref().clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_is_not_kept_and_a_value_is() {
        let file = std::env::temp_dir().join(format!("kit-file-memo-{}", std::process::id()));
        fs::write(&file, "x").unwrap();
        fs::File::options().write(true).open(&file).unwrap().set_modified(SystemTime::now() - SETTLED * 2).unwrap();
        let file = file.to_string_lossy();
        let memo: FileMemo<u32> = FileMemo::new();
        assert_eq!(memo.try_get(&file, || Err("locked")), Err("locked"));
        assert_eq!(memo.try_get(&file, || Ok::<u32, &str>(7)).as_deref(), Ok(&7), "asked again though the file is the same");
        assert_eq!(memo.try_get(&file, || Err("locked")).as_deref(), Ok(&7));
        assert_eq!(*memo.get(&file, || 8), 7);
        fs::remove_file(file.as_ref()).unwrap();
    }
}
