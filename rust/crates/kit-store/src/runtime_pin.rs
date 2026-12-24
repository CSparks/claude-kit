//! Marks the runtime copy a long-lived kit process was loaded from as in use (scripts/runtime-pin.mjs). A resident
//! process has no exit handler to rely on: the caller removes the mark with `unpin_runtime`.

use std::path::Path;

use kit_base::jspath::{self, Style};

use crate::js::{number, pattern};

const MARKS: &str = ".in-use";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn sha_name(root: &str) -> Option<&str> {
    let name = jspath::basename(Style::native(), root);
    pattern!(r"^[0-9a-f]{7,40}\z").is_match(name).then_some(name)
}

/// Writes `<root>/.in-use/<pid>`; None when `root` is a repo checkout, not a runtime copy.
pub fn pin_runtime(root: &str, pid: u32, now_iso: &str) -> std::io::Result<Option<String>> {
    if sha_name(root).is_none() {
        return Ok(None);
    }
    let marks = join(&[root, MARKS]);
    std::fs::create_dir_all(&marks)?;
    let mark = join(&[&marks, &pid.to_string()]);
    std::fs::write(&mark, now_iso)?;
    Ok(Some(mark))
}

pub fn unpin_runtime(mark: &str) {
    // A mark whose process is gone holds nothing, so one left behind is harmless.
    let _ = std::fs::remove_file(mark);
}

/// The live pids that pinned `dir`.
pub fn live_users(dir: &str, alive: &dyn Fn(u32) -> bool) -> Vec<u32> {
    let marks = join(&[dir, MARKS]);
    if !Path::new(&marks).exists() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(marks) else { return Vec::new() };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
        .iter()
        .map(|name| number(name))
        .filter(|n| n.fract() == 0.0 && *n > 0.0 && *n <= f64::from(u32::MAX))
        .map(|n| n as u32)
        .filter(|&pid| alive(pid))
        .collect()
}

/// The runtime sha `root` is named for, or "repo".
pub fn runtime_tag(root: &str) -> String {
    sha_name(root).unwrap_or("repo").to_string()
}
