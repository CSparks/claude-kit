//! Cargo's own lock on a profile folder. Cargo holds an operating-system lock on `<profile>/.cargo-lock`, newer versions also on
//! `.cargo-build-lock` and `.cargo-artifact-lock`, while it compiles, and waits for it before it starts. A folder cleared under
//! the same locks has no cargo in it, whoever started one.

use std::fs::File;
use std::sync::LazyLock;

use regex::Regex;

use crate::stat::{listed, join};

static LOCK_FILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\.cargo.*lock$").expect("fixed pattern"));
/// What Windows answers a read of a file another program holds.
#[cfg(windows)]
const HELD_ERRORS: [u32; 2] = [windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION, windows_sys::Win32::Foundation::ERROR_LOCK_VIOLATION];

pub fn lock_files(profile: &str) -> Vec<String> {
    listed(profile).unwrap_or_default().into_iter().filter(|entry| LOCK_FILE.is_match(&entry.name)).map(|entry| join(profile, &entry.name)).collect()
}

/// Whether one is locked now. Elsewhere than on Windows a lock does not show, and the answer is no.
#[cfg(windows)]
pub fn held_by_cargo(profile: &str) -> bool {
    let is_held = |file: &String| std::fs::read(file).is_err_and(|why| why.raw_os_error().is_some_and(|code| HELD_ERRORS.contains(&(code as u32))));
    lock_files(profile).iter().any(is_held)
}

#[cfg(not(windows))]
pub fn held_by_cargo(_profile: &str) -> bool {
    false
}

/// The locks of one profile folder; dropping it, by a panic too, gives them back.
pub struct Held(Vec<File>);

impl Drop for Held {
    fn drop(&mut self) {
        for file in &self.0 {
            let _ = file.unlock();
        }
    }
}

/// Takes every lock of the folder, `None` when cargo has one, when there is no lock file and when one cannot be taken: the folder
/// must then be left alone.
pub fn hold_profile(profile: &str) -> Option<Held> {
    let files = lock_files(profile);
    if files.is_empty() {
        return None;
    }
    let mut held = Held(Vec::new());
    for file in files {
        let opened = File::options().read(true).write(true).open(file).ok()?;
        opened.try_lock().ok()?;
        held.0.push(opened);
    }
    Some(held)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_held_once_and_given_back() {
        let dir = std::env::temp_dir().join(format!("kit-sweep-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let profile = dir.to_string_lossy().into_owned();
        assert!(hold_profile(&profile).is_none(), "nothing to lock");
        for name in [".cargo-lock", ".cargo-build-lock"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        assert!(!held_by_cargo(&profile));
        let second = File::options().read(true).write(true).open(dir.join(".cargo-build-lock")).unwrap();
        second.try_lock().unwrap();
        assert_eq!((hold_profile(&profile).is_none(), held_by_cargo(&profile)), (true, cfg!(windows)), "another has one of them");
        second.unlock().unwrap();
        let held = hold_profile(&profile).unwrap();
        assert!(second.try_lock().is_err() && hold_profile(&profile).is_none());
        drop(held);
        assert!(hold_profile(&profile).is_some());
        drop(second);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
