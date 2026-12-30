//! What the runtime folder holds.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use kit_base::guarded_delete::is_plain_folder;
use kit_base::jspath::{self, Style};
use kit_base::published_link::CURRENT;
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

/// The sha of the copy `current` leads to, "" when it leads nowhere.
pub fn current_sha(runtime: &str) -> String {
    jspath::realpath(&current(runtime)).map_or_else(String::new, |copy| jspath::basename(Style::native(), &copy).to_string())
}

/// The sha `current` left at its last move, "" when none is recorded.
pub fn previous(runtime: &str) -> String {
    fs::read_to_string(join(&[runtime, PREVIOUS])).map_or_else(|_| String::new(), |sha| sha.trim().to_string())
}

pub fn record_previous(runtime: &str, sha: &str) -> std::io::Result<()> {
    kit_base::whole_write::write(join(&[runtime, PREVIOUS]), format!("{sha}\n"))
}
