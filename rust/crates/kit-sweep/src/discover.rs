//! Finds cargo's build folders at any depth under a root.
//!
//! A folder is one when it holds a profile folder (`debug`, `release`, `<triple>/<profile>`), and that holds `.fingerprint`,
//! `deps` or `incremental`. A build folder in a build folder is a lane of it. The walk goes into neither, nor into
//! `node_modules`, `.git` and `.venv`.
//!
//! `cargo` says that cargo made it: a profile folder holds a `.fingerprint`, and the first line of `CACHEDIR.TAG` is cargo's
//! signature or the folder is a primary target beside a `Cargo.toml`. A marker can be planted in source, so only such a folder
//! may be cleared; any other is measured. A primary target is `<crate>/target` outside a worktree: never deleted whole.
//!
//! One kind of link is followed: a primary target's `debug` or `release` folder, moved to another drive, and only to a folder
//! with profile markers outside any source tree. The profile keeps the link's path.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use regex::Regex;

use crate::safety::is_outside_source;
use crate::stat::{entries, exists, join, stat, Entry};

const SIGNATURE: &str = "Signature: 8a477f597d28d172789f06886806bc55";
const PRUNED: [&str; 3] = ["node_modules", ".git", ".venv"];
const PROFILES: [&str; 2] = ["debug", "release"];
const PROFILE_MARKERS: [&str; 3] = [".fingerprint", "deps", "incremental"];
const TAG: &str = "CACHEDIR.TAG";
const MOST_LANES_DEEP: usize = 3;
static TRIPLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(x86_64|aarch64|i[3-6]86|arm\w*|thumb\w+|wasm(32|64)|riscv\w+|powerpc\w*|s390x|mips\w*|loongarch\w+)-").expect("fixed pattern")
});

#[derive(Clone, Debug, PartialEq)]
pub struct BuildDir {
    pub dir: String,
    pub primary: bool,
    pub cargo: bool,
    pub profiles: Vec<String>,
    pub lanes: Vec<BuildDir>,
}

fn dirname(path: &str) -> String {
    jspath::dirname(Style::native(), path)
}

fn basename(path: &str) -> &str {
    jspath::basename(Style::native(), path)
}

fn subfolders(dir: &str) -> Vec<Entry> {
    entries(dir).into_iter().filter(|entry| entry.is_dir && !entry.is_link).collect()
}

pub fn is_profile(dir: &str) -> bool {
    PROFILE_MARKERS.iter().any(|marker| exists(&join(dir, marker)))
}

fn has_signature(dir: &str) -> bool {
    let tag = std::fs::read(join(dir, TAG)).unwrap_or_default();
    let line = String::from_utf8_lossy(&tag).split('\n').next().unwrap_or("").trim().to_string();
    line == SIGNATURE
}

fn is_primary(dir: &str) -> bool {
    basename(dir) == "target" && exists(&join(&dirname(dir), "Cargo.toml")) && !dir.split(Style::native().sep()).any(|part| part == "worktrees")
}

/// The real folder behind a profile link that is followed; `None` for no link, one that is not followed and one that leads
/// nowhere.
pub fn linked_profile(path: &str) -> Option<String> {
    if !PROFILES.contains(&basename(path)) || !is_primary(&dirname(path)) || !stat(path)?.is_link {
        return None;
    }
    jspath::realpath(path).filter(|real| is_profile(real) && is_outside_source(real))
}

fn profiles_of(dir: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in entries(dir) {
        let path = join(dir, &entry.name);
        if PROFILES.contains(&entry.name.as_str()) {
            let is_one = if entry.is_link { linked_profile(&path).is_some() } else { entry.is_dir && is_profile(&path) };
            found.extend(is_one.then_some(path));
        } else if entry.is_dir && TRIPLE.is_match(&entry.name) {
            found.extend(subfolders(&path).iter().map(|profile| join(&path, &profile.name)).filter(|profile| is_profile(profile)));
        }
    }
    found
}

fn describe(dir: &str, primary: bool, depth: usize) -> Option<BuildDir> {
    let profiles = profiles_of(dir);
    if profiles.is_empty() {
        return None;
    }
    let is_lane = |entry: &Entry| !PROFILES.contains(&entry.name.as_str()) && !TRIPLE.is_match(&entry.name);
    let lanes = if depth < MOST_LANES_DEEP {
        subfolders(dir).iter().filter(|entry| is_lane(entry)).filter_map(|entry| describe(&join(dir, &entry.name), false, depth + 1)).collect()
    } else {
        Vec::new()
    };
    let cargo = (primary || has_signature(dir)) && profiles.iter().any(|profile| exists(&join(profile, PROFILE_MARKERS[0])));
    Some(BuildDir { dir: dir.to_string(), primary, cargo, profiles, lanes })
}

/// The folders directly in `dir` that a walk goes into.
pub fn walkable(dir: &str) -> Vec<String> {
    subfolders(dir).iter().filter(|entry| !PRUNED.contains(&entry.name.as_str())).map(|entry| join(dir, &entry.name)).collect()
}

/// The build folders under `root`. `skip` leaves a folder and all beneath it unread.
pub fn find_build_dirs(root: &str, skip: &dyn Fn(&str) -> bool) -> Vec<BuildDir> {
    if skip(root) {
        return Vec::new();
    }
    match build_dir_at(root) {
        Some(found) => vec![found],
        None => walkable(root).iter().flat_map(|dir| find_build_dirs(dir, skip)).collect(),
    }
}

/// The build folder that `dir` is.
pub fn build_dir_at(dir: &str) -> Option<BuildDir> {
    describe(dir, is_primary(dir), 0)
}
