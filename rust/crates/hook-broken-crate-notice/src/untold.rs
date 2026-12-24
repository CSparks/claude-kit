//! The markers a writer is still to be told of, read again only when the marker folder's files changed. A marker is
//! rewritten in place, so the folder's own time shows nothing: each file's time and size do, taken from the listing.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use hook_file_rules::broken_crates::{Marker, Markers};

/// Name, time and size of each file of the marker folder.
type Stamp = Vec<(String, Option<SystemTime>, u64)>;

struct Read {
    stamp: Stamp,
    /// Whom a marker of that reading had not told. None joins them without a file changing: a marker only expires.
    waiting: HashSet<String>,
}

/// By marker folder.
static READ: LazyLock<Mutex<HashMap<String, Read>>> = LazyLock::new(Mutex::default);

fn stamp_of(dir: &str) -> Stamp {
    let Ok(entries) = fs::read_dir(dir) else { return Stamp::new() };
    let mut stamp: Stamp = entries
        .flatten()
        .map(|entry| {
            let meta = entry.metadata().ok();
            let modified = meta.as_ref().and_then(|meta| meta.modified().ok());
            (entry.file_name().to_string_lossy().into_owned(), modified, meta.map_or(0, |meta| meta.len()))
        })
        .collect();
    stamp.sort();
    stamp
}

/// [`Markers::broken_for`], answered without opening a marker when the last reading of these files had none for
/// `writer`.
pub(crate) fn broken_for(markers: &Markers, writer: &str, now_ms: i64) -> Vec<Marker> {
    let stamp = stamp_of(&markers.dir);
    if stamp.is_empty() {
        return Vec::new();
    }
    let known = READ.lock().unwrap_or_else(PoisonError::into_inner);
    if known.get(&markers.dir).is_some_and(|read| read.stamp == stamp && !read.waiting.contains(writer)) {
        return Vec::new();
    }
    drop(known);
    let all = markers.read(now_ms);
    let waiting = all.iter().filter(|marker| !marker.told.contains(&marker.writer)).map(|marker| marker.writer.clone()).collect();
    READ.lock().unwrap_or_else(PoisonError::into_inner).insert(markers.dir.clone(), Read { stamp, waiting });
    all.into_iter().filter(|marker| marker.writer == writer && !marker.told.iter().any(|told| told == writer)).collect()
}
