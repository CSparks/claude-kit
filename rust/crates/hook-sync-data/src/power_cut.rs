//! What a power cut leaves in the data repo: lock files of a git that no longer runs, and files whose last write reached the
//! disk as zeros.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use hook_file_rules::git_refs::git_dirs;

/// The files of a store that hold text, and so never a zero byte.
const TEXT: [&str; 6] = ["md", "jsonl", "json", "yml", "yaml", "txt"];

fn remove_before(dir: &Path, booted: SystemTime, deeper: bool) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, Ok(meta)) = (entry.path(), entry.metadata()) else { continue };
        if meta.is_dir() {
            if deeper {
                remove_before(&path, booted, true);
            }
        } else if path.extension().is_some_and(|ext| ext == "lock") && meta.modified().is_ok_and(|written| written < booted) {
            let _ = fs::remove_file(path);
        }
    }
}

/// Removes git's lock files from before the machine started: the git that held one is gone, and what it had not put in
/// place by then counts for nothing. Any other lock may be in use and stays.
pub fn clear_dead_locks(data: &str) {
    let booted = SystemTime::UNIX_EPOCH + Duration::from_secs(sysinfo::System::boot_time());
    let Some(dirs) = git_dirs(data) else { return };
    remove_before(Path::new(&dirs.common), booted, false);
    remove_before(&Path::new(&dirs.common).join("refs"), booted, true);
}

/// The changed text files that hold zero bytes, from `git status --porcelain -z`.
pub fn damaged(data: &str, status: &str) -> Vec<String> {
    let changed = status.split('\0').filter_map(|entry| entry.get(3..)).filter(|path| TEXT.iter().any(|ext| path.ends_with(&format!(".{ext}"))));
    changed.filter(|path| fs::read(Path::new(data).join(path)).is_ok_and(|bytes| bytes.contains(&0))).map(str::to_string).collect()
}
