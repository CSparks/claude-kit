//! What the runtime folder holds.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use kit_base::guarded_delete::is_plain_folder;
use kit_base::jspath::{self, Style};
use kit_base::published_link::{current_sha, CURRENT};
use kit_base::runtime_path::is_sealed_copy_name;

const PREVIOUS: &str = "previous";

pub fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

pub fn exists(path: &str) -> bool {
    Path::new(path).exists()
}

/// A published copy: its sha and when its folder last changed, in milliseconds since the epoch.
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    pub sha: String,
    pub changed_ms: i64,
}

/// The published copies of `runtime`, the newest first. A link of such a name is none.
pub fn copies(runtime: &str) -> Vec<Copy> {
    let read = |entry: fs::DirEntry| {
        let sha = entry.file_name().into_string().ok().filter(|name| is_sealed_copy_name(name))?;
        let changed = is_plain_folder(&entry.path()).then(|| entry.metadata()).and_then(Result::ok)?.modified().ok()?;
        Some(Copy { sha, changed_ms: i64::try_from(changed.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()? })
    };
    let mut found: Vec<Copy> = fs::read_dir(runtime).into_iter().flatten().flatten().filter_map(read).collect();
    found.sort_by_key(|copy| std::cmp::Reverse(copy.changed_ms));
    found
}

pub fn current(runtime: &str) -> String {
    join(&[runtime, CURRENT])
}

/// The sha `current` left at its last move, "" when none is recorded. A record that names where `current` still leads is of a
/// move that never happened, and the copy left before that one stands behind it.
pub fn previous(runtime: &str) -> String {
    let record = fs::read_to_string(join(&[runtime, PREVIOUS])).unwrap_or_default();
    let leads = current_sha(runtime);
    record.split_whitespace().find(|sha| **sha != leads).unwrap_or_default().to_string()
}

/// Records the copies `current` left, the last one first; "" is none.
pub fn record_previous(runtime: &str, left: &[&str]) -> std::io::Result<()> {
    let file = join(&[runtime, PREVIOUS]);
    let record: String = left.iter().filter(|sha| !sha.is_empty()).map(|sha| format!("{sha}\n")).collect();
    if record.is_empty() { fs::remove_file(file) } else { kit_base::whole_write::write(file, record) }
}
