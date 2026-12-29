//! The markers that name a writer, read again only when the marker folder's files changed. A marker is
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
    /// Whom the markers of that reading name. None joins them without a file changing: a marker only expires.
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

/// The markers naming `writer`, told or not, answered without opening one when the last reading of these files had none
/// for it.
pub(crate) fn marks_of(markers: &Markers, writer: &str, now_ms: i64) -> Vec<Marker> {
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
    let waiting = all.iter().flat_map(|marker| std::iter::once(&marker.writer).chain(&marker.candidates).cloned()).collect();
    READ.lock().unwrap_or_else(PoisonError::into_inner).insert(markers.dir.clone(), Read { stamp, waiting });
    all.into_iter().filter(|marker| marker.names(writer)).collect()
}
