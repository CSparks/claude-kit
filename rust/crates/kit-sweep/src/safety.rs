//! Whether a build folder may be deleted whole. The sweep runs with nobody watching, and every marker it knows a build folder by
//! can be planted in source. So it takes all of: a build folder of cargo's, not the scan's root, no primary target, a name like a
//! target's or a lane of one, no `Cargo.toml`, `.git` or `src` in it, nothing cargo did not make, and no path tracked by git. A
//! git that cannot answer keeps it.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::repo_git::{place_of, run};
use kit_base::Env;
use regex::Regex;

use crate::discover::BuildDir;
use crate::stat::{beneath, exists, join, listed};

/// A git that takes longer leaves the folder where it is.
const GIT_LIMIT_MS: u64 = 30_000;

const CARGO_ENTRIES: [&str; 5] = ["CACHEDIR.TAG", ".rustc_info.json", ".rustdoc_fingerprint.json", ".future-incompat-report.json", "doc"];
const SOURCE_MARKERS: [&str; 3] = ["Cargo.toml", ".git", "src"];
const CHECKOUT_MARKERS: [&str; 2] = [".git", "Cargo.toml"];
static TARGET_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(target|target-.+|.+-target)$").expect("fixed pattern"));

/// Whether a folder reached through a link may be cleared: not one that holds source or lies in a git checkout or a crate.
pub fn is_outside_source(real: &str) -> bool {
    if SOURCE_MARKERS.iter().any(|marker| exists(&join(real, marker))) {
        return false;
    }
    let mut at = real.to_string();
    loop {
        let above = jspath::dirname(Style::native(), &at);
        if above == at {
            return true;
        }
        if CHECKOUT_MARKERS.iter().any(|marker| exists(&join(&above, marker))) {
            return false;
        }
        at = above;
    }
}

fn tracked_reason(dir: &str, env: &Env) -> Option<String> {
    let unsure = || Some("git could not confirm it is untracked".to_string());
    let Ok(place) = place_of(dir) else { return unsure() };
    // The index may hold a name in another letter case than the disk.
    let below = format!(":(icase,literal){}", place.below);
    match run(dir, &["--no-optional-locks", "ls-files", "--", &below], None, Some(GIT_LIMIT_MS), env, &[]) {
        Ok(ran) if ran.succeeded() => (!ran.stdout.is_empty()).then(|| "git tracks files inside it".to_string()),
        _ => unsure(),
    }
}

fn search(dir: &str, mine: &[String]) -> Option<String> {
    // A folder that cannot be listed may hold anything.
    let Some(entries) = listed(dir) else { return Some(dir.to_string()) };
    entries.iter().filter(|entry| !CARGO_ENTRIES.contains(&entry.name.as_str())).map(|entry| join(dir, &entry.name)).filter(|path| !mine.contains(path)).find_map(|path| {
        let inner = beneath(&path);
        if mine.iter().any(|own| own.starts_with(&inner)) { search(&path, mine) } else { Some(path) }
    })
}

/// The first entry beside the profile folders that cargo did not make. What lies in a profile folder is the inventory's.
pub fn foreign_entry(build: &BuildDir) -> Option<String> {
    let mine: Vec<String> = build.profiles.iter().cloned().chain(build.lanes.iter().map(|lane| lane.dir.clone())).collect();
    search(&build.dir, &mine).or_else(|| build.lanes.iter().find_map(foreign_entry))
}

/// Why the folder stays, `None` when it may go. `in_cargo_folder` says that it is a lane of a build folder of cargo's.
pub fn whole_dir_blocker(build: &BuildDir, root: &str, in_cargo_folder: bool, env: &Env) -> Option<String> {
    let style = Style::native();
    let said = |why: &str| Some(why.to_string());
    if !build.cargo {
        return said("not a verified cargo build dir");
    }
    if jspath::normalize(style, &build.dir) == jspath::normalize(style, root) {
        return said("it is the scan root");
    }
    if build.primary {
        return said("it is the primary target");
    }
    let above = jspath::dirname(style, &build.dir);
    let is_target = |path: &str| TARGET_NAME.is_match(jspath::basename(style, path));
    if !is_target(&build.dir) && !is_target(&above) && !in_cargo_folder {
        return said("its name is not a target dir");
    }
    if let Some(marker) = SOURCE_MARKERS.iter().find(|marker| exists(&join(&build.dir, marker))) {
        return Some(format!("it contains {marker}"));
    }
    if let Some(foreign) = foreign_entry(build) {
        return Some(format!("cargo did not make {foreign}"));
    }
    tracked_reason(&build.dir, env)
}
