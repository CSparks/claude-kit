//! A byte-identical rename (hooks/lib/identical-renames.mjs): a path git has staged as the destination of an R100
//! rename whose working-tree content still equals the staged blob. A move authors nothing.

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::exec::git_try;
use kit_base::Env;
use regex::Regex;

use crate::js;

use super::pattern;

const IDENTICAL: &str = "R100";

static SCORED_STATUS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[RC][0-9]+$"));
static RAW_META: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"^:([0-9]+) ([0-9]+) ([0-9a-f]+) ([0-9a-f]+) ([^{}]+)$", js::SPACE_CLASS))
});

/// Destination paths of the R100 renames in `git diff --raw -z` output whose two entries carry the same blob id and mode.
pub fn identical_rename_targets(raw: &str) -> HashSet<String> {
    let parts: Vec<&str> = raw.split('\0').collect();
    let mut renames = HashSet::new();
    let mut i = 0;
    while i < parts.len() {
        if let Some(meta) = RAW_META.captures(parts[i]) {
            let field = |n: usize| meta.get(n).map_or("", |m| m.as_str());
            if !SCORED_STATUS.is_match(field(5)) {
                i += 1;
            } else {
                if field(5) == IDENTICAL && field(1) == field(2) && field(3) == field(4) {
                    if let Some(target) = parts.get(i + 2) {
                        renames.insert(target.to_string());
                    }
                }
                i += 2;
            }
        }
        i += 1;
    }
    renames
}

fn listed(out: &str) -> impl Iterator<Item = String> + '_ {
    out.split('\0').filter(|p| !p.is_empty()).map(str::to_string)
}

fn staged_identical_renames(root: &str, env: &Env) -> HashSet<String> {
    let listing = git_try(&["diff", "--cached", "-M", "--raw", "--no-abbrev", "-z"], root, env);
    if listing.ok { identical_rename_targets(&listing.out) } else { HashSet::new() }
}

/// The paths in `rels` that are unchanged R100 rename destinations.
pub fn identical_renames(root: &str, rels: &[String], env: &Env) -> HashSet<String> {
    if rels.is_empty() {
        return HashSet::new();
    }
    let staged = staged_identical_renames(root, env);
    let candidates: Vec<&String> = rels.iter().filter(|rel| staged.contains(*rel)).collect();
    if candidates.is_empty() {
        return HashSet::new();
    }
    let listing = git_try(&["diff", "--name-only", "-z"], root, env);
    if !listing.ok {
        return HashSet::new();
    }
    let edited: HashSet<String> = listed(&listing.out).collect();
    candidates.into_iter().filter(|rel| !edited.contains(*rel)).cloned().collect()
}

/// `rels` without the unchanged rename destinations.
pub fn unmoved_hand_writes(root: &str, rels: &[String], env: &Env) -> Vec<String> {
    let moved = identical_renames(root, rels, env);
    rels.iter().filter(|rel| !moved.contains(*rel)).cloned().collect()
}

/// True when every change under `pathspec` is an unchanged R100 rename destination and nothing there is untracked.
pub fn only_identical_renames(root: &str, pathspec: &str, env: &Env) -> bool {
    let changed = git_try(&["diff", "--name-only", "-z", "HEAD", "--", pathspec], root, env);
    let untracked = git_try(&["ls-files", "--others", "--exclude-standard", "-z", "--", pathspec], root, env);
    if !changed.ok || !untracked.ok || listed(&untracked.out).next().is_some() {
        return false;
    }
    let paths: Vec<String> = listed(&changed.out).collect();
    identical_renames(root, &paths, env).len() == paths.len()
}
