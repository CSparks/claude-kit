//! What a power cut leaves in the data repo: lock files of a git that no longer runs, and files whose last write reached the
//! disk as zeros.

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, SystemTime};

use hook_file_rules::git_refs::git_dirs;

const SECOND_LOOK: Duration = Duration::from_millis(500);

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

/// The changed text files, from `git status --porcelain -z`, that hold zero bytes, and the items git knows that are empty
/// now. A log may be emptied on purpose, an item never is.
pub fn damaged(data: &str, status: &str) -> Vec<String> {
    let is = |path: &str, ext: &str| path.ends_with(&format!(".{ext}"));
    let changed = status.split('\0').filter_map(|entry| Some((entry.get(..2)?, entry.get(3..)?))).filter(|(_, path)| TEXT.iter().any(|ext| is(path, ext)));
    let bad = |state: &str, path: &str| {
        fs::read(Path::new(data).join(path)).is_ok_and(|bytes| bytes.contains(&0) || (bytes.is_empty() && state != "??" && is(path, "md")))
    };
    let mut found: Vec<(&str, &str)> = changed.filter(|(state, path)| bad(state, path)).collect();
    // A file being rewritten at this moment reads as damaged once; one the power cut left stays so.
    if !found.is_empty() {
        thread::sleep(SECOND_LOOK);
        found.retain(|(state, path)| bad(state, path));
    }
    found.into_iter().map(|(_, path)| path.to_string()).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_file_caught_in_the_middle_of_its_rewrite_is_looked_at_again() {
        let dir = std::env::temp_dir().join(format!("second-look-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("rewritten.md"), "").unwrap();
        std::fs::write(dir.join("left.md"), "").unwrap();
        let data = dir.to_string_lossy().into_owned();
        let found = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(super::SECOND_LOOK / 5);
                std::fs::write(dir.join("rewritten.md"), "whole\n").unwrap();
            });
            super::damaged(&data, " M rewritten.md\0 M left.md\0")
        });
        assert_eq!(found, ["left.md"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
