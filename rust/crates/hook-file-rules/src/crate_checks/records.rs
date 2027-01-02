//! The append-only record of checks, and which edited crates no check vouches for.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use kit_base::exec::git_try;
use kit_base::jspath::{dirname, join, Style};
use kit_base::repo_fs::head_commit;
use kit_base::{jstext, Env};
use kit_broker::slots::cargo_scope_dirs::in_scope;
use kit_store::checkout_holder::Entry;
use kit_store::frameworks::check_roots::{check_trees, outermost_root};
use kit_store::frameworks::turn_writes::index_blobs;
use kit_store::tool_writes::{is_blob, same_writer_id, writer_id};
use kit_store::turn_state::TurnStore;
use serde_json::{Map, Value};

use crate::pattern::lazy;

const SLOT: &str = "cratechecks";
const RECORDS_MAX: usize = 400;
const STATUS_PATH_AT: usize = 3;

fn low_slash(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

fn strings(value: Option<&Value>) -> Option<Vec<String>> {
    Some(value?.as_array()?.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckRecord {
    pub writer: String,
    pub ts: i64,
    pub ok: bool,
    pub scope: Vec<String>,
    /// On a failed check, the crate folders its diagnostics name; the check fails only those.
    pub failed: Option<Vec<String>>,
    /// Killed, timed out, or its compiler died: it credits nothing and condemns no other crate.
    pub unfinished: bool,
    /// Every error is in a file another live writer holds and this one never edited: its writer owes nothing for it.
    pub theirs: bool,
    /// A pass nothing proves ran to its end: it is credited, and dates no working crate.
    pub unproven: bool,
    /// No later than the compile began; `None` when the record cannot say.
    pub from: Option<i64>,
}

impl CheckRecord {
    fn from_value(value: &Value) -> CheckRecord {
        CheckRecord {
            writer: value["w"].as_str().unwrap_or("").to_string(),
            ts: value["ts"].as_i64().unwrap_or(0),
            ok: value["ok"].as_bool().unwrap_or(false),
            scope: strings(value.get("scope")).unwrap_or_default(),
            failed: strings(value.get("failed")),
            unfinished: value["unfinished"].as_bool() == Some(true),
            theirs: value["theirs"].as_bool() == Some(true),
            unproven: value["unproven"].as_bool() == Some(true),
            from: value["from"].as_i64(),
        }
    }

    fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("w".into(), self.writer.clone().into());
        map.insert("ts".into(), self.ts.into());
        map.insert("ok".into(), self.ok.into());
        map.insert("scope".into(), self.scope.clone().into());
        if let Some(failed) = &self.failed {
            map.insert("failed".into(), failed.iter().map(|p| p.replace('\\', "/").to_lowercase()).collect::<Vec<_>>().into());
        }
        if self.unfinished {
            map.insert("unfinished".into(), true.into());
        }
        if self.theirs {
            map.insert("theirs".into(), true.into());
        }
        if self.unproven {
            map.insert("unproven".into(), true.into());
        }
        if let Some(from) = self.from {
            map.insert("from".into(), from.into());
        }
        Value::Object(map)
    }
}

/// Writes the record under the outermost superproject of `root`.
pub fn record_check(turns: &TurnStore, root: &str, check: &CheckRecord, env: &Env) {
    turns.append_record(&outermost_root(root, env), SLOT, &check.to_value());
}

/// The newest checks of every root that can hold one, oldest first. A ledger grows without bound, so only the lines
/// that can be among the newest are parsed.
pub fn read_checks(turns: &TurnStore, root: &str, env: &Env) -> Vec<CheckRecord> {
    let mut all: Vec<CheckRecord> = check_trees(root, env)
        .iter()
        .flat_map(|tree| turns.read_last_records(tree, SLOT, RECORDS_MAX))
        .map(|value| CheckRecord::from_value(&value))
        .collect();
    all.sort_by_key(|c| c.ts);
    all.split_off(all.len().saturating_sub(RECORDS_MAX))
}

pub struct Culprit<'a> {
    pub file: String,
    pub claimant: &'a Entry,
}

/// The other live writers claiming a failing file. `rel_of(tree, file)` is the file's key in a claimant's claims.
pub fn culprits<'a>(
    files: &[String],
    writer: &str,
    claimants: &'a [Entry],
    rel_of: &dyn Fn(&str, &str) -> String,
) -> Vec<Culprit<'a>> {
    let text = |entry: &Entry, key: &str| entry.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let mut found = Vec::new();
    for file in files {
        for claimant in claimants {
            let theirs = writer_id(&text(claimant, "session"), &text(claimant, "agent"));
            let claims = claimant.get("claims").and_then(Value::as_object);
            if !same_writer_id(&theirs, writer) && claims.is_some_and(|m| m.contains_key(&rel_of(&text(claimant, "tree"), file))) {
                found.push(Culprit { file: file.clone(), claimant });
            }
        }
    }
    found
}

/// Whether a manifest opens a workspace and is no package itself.
fn is_only_a_workspace(manifest: &str) -> bool {
    let has = |table: &regex::Regex| table.is_match(manifest);
    has(lazy!(r"(?m)^{S}*\[workspace[\].]")) && !has(lazy!(r"(?m)^{S}*\[package\]"))
}

/// The nearest folder above `file` holding a `Cargo.toml`, empty when none or when that is only a workspace's: a file
/// beside its crates, such as one in the target folder, is of none of them.
pub fn crate_dir_of(file: &str) -> String {
    let style = Style::native();
    let mut dir = dirname(style, file);
    loop {
        let manifest = join(style, &[&dir, "Cargo.toml"]);
        if Path::new(&manifest).exists() {
            let only_a_workspace = std::fs::read(&manifest).is_ok_and(|bytes| is_only_a_workspace(&String::from_utf8_lossy(&bytes)));
            return if only_a_workspace { String::new() } else { dir };
        }
        let parent = dirname(style, &dir);
        if parent == dir {
            return String::new();
        }
        dir = parent;
    }
}

/// The files of `tree` with changes no commit holds yet, as lower-case slash paths; `None` when git cannot say. Starts
/// git once an event for each tree.
pub fn uncommitted_files(tree: &str, env: &Env) -> Option<Arc<HashSet<String>>> {
    env.once("uncommitted-files", tree, |env| changed_in(tree, env).map(Arc::new))
}

/// Whether an edit of `rel` made at `at_ms` is older than the newest commit of it while the file has changes again: what
/// is uncommitted there now is a later writer's. False where git cannot say.
pub fn committed_since(tree: &str, rel: &str, at_ms: i64, env: &Env) -> bool {
    const SECOND_MS: i64 = 1000;
    let is_changed = uncommitted_files(tree, env).is_some_and(|dirty| dirty.contains(&low_slash(rel)));
    is_changed
        && env.once("committed-at", &format!("{tree}\n{rel}"), |env| {
            let newest = git_try(&["log", "-1", "--format=%ct", "--", rel], tree, env);
            newest.ok.then(|| newest.out.trim().parse::<i64>().ok()).flatten().map(|seconds| seconds * SECOND_MS)
        })
        .is_some_and(|committed| committed >= at_ms)
}

fn changed_in(tree: &str, env: &Env) -> Option<HashSet<String>> {
    let status = git_try(&["-c", "core.quotepath=off", "status", "--porcelain", "-uall"], tree, env);
    status.ok.then(|| {
        status
            .out
            .split('\n')
            .filter(|line| !line.is_empty())
            .map(|line| {
                let path = line.get(STATUS_PATH_AT..).unwrap_or("");
                let path = path.rsplit(" -> ").next().unwrap_or(path);
                let path = path.strip_prefix('"').unwrap_or(path);
                low_slash(path.strip_suffix('"').unwrap_or(path))
            })
            .collect()
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unverified {
    pub crate_dir: String,
    pub failed: bool,
    pub unfinished: bool,
}

/// Where [`unverified_crates`] learns which edits no commit holds yet.
#[derive(Clone, Copy)]
pub enum Uncommitted {
    /// `git status` of the tree.
    Git,
    /// The repo's index against the edited files, with no git process. A change staged and not committed reads as
    /// committed.
    Index,
}

/// Of `paths`, those whose bytes are not the blob the index lists, as [`uncommitted_files`] spells them; `None` when
/// only git can tell or the repo has no commit.
fn unlike_index(tree: &str, paths: &[&str]) -> Option<HashSet<String>> {
    if head_commit(tree).is_empty() {
        return None;
    }
    let blobs = index_blobs(tree, paths.iter().copied())?;
    let differs = |path: &str| match (blobs.get(path), std::fs::read(join(Style::native(), &[tree, path]))) {
        (Some(id), Ok(bytes)) => !is_blob(&bytes, id),
        (None, Err(_)) => false,
        _ => true,
    };
    Some(paths.iter().copied().filter(|path| differs(path)).map(low_slash).collect())
}

pub struct UnverifiedQuery<'a> {
    pub uncommitted: Uncommitted,
    pub trees: &'a [String],
    pub writer: &'a str,
    pub checks: &'a [CheckRecord],
    /// An edit newer than this is not counted.
    pub not_after: i64,
    /// Nor is one older than this.
    pub since: i64,
}

fn covers(check: &CheckRecord, crate_dir: &str) -> bool {
    let lib = join(Style::native(), &[crate_dir, "src", "lib.rs"]);
    !check.scope.is_empty() && in_scope(&lib, &check.scope.iter().map(String::as_str).collect::<Vec<_>>())
}

fn proves(check: &CheckRecord, crate_dir: &str) -> bool {
    check.ok && !check.unproven && !check.unfinished && covers(check, crate_dir)
}

/// When any writer's check last proved `crate_dir` compiles.
pub fn last_compiled(checks: &[CheckRecord], crate_dir: &str) -> Option<i64> {
    checks.iter().filter(|c| proves(c, crate_dir)).map(|c| c.ts).max()
}

/// When `writer`'s newest passing check over `crate_dir` was, 0 with none.
pub fn last_green(checks: &[CheckRecord], writer: &str, crate_dir: &str) -> i64 {
    checks.iter().filter(|c| c.ok && c.writer == writer && covers(c, crate_dir)).map(|c| c.ts).max().unwrap_or(0)
}

/// The crates `writer` edited after its last covering check, or that failed in it. An edit of a file no uncommitted
/// change holds is not counted: a commit landed it.
pub fn unverified_crates(turns: &TurnStore, query: &UnverifiedQuery, env: &Env) -> Vec<Unverified> {
    let mut last_edit: Vec<(String, i64)> = Vec::new();
    let own_lines = jstext::to_json(&Value::from(query.writer));
    for tree in query.trees {
        let records = turns.read_records_containing(tree, "toolwrites", &own_lines);
        let edits: Vec<(&str, i64)> = records
            .iter()
            .filter(|edit| edit["w"].as_str() == Some(query.writer))
            .map(|edit| (edit["p"].as_str().unwrap_or(""), edit["ts"].as_i64().unwrap_or(0)))
            .filter(|&(path, ts)| path.to_lowercase().ends_with(".rs") && ts <= query.not_after && ts >= query.since)
            .collect();
        let dirty = match query.uncommitted {
            Uncommitted::Git => uncommitted_files(tree, env),
            Uncommitted::Index => unlike_index(tree, &edits.iter().map(|&(path, _)| path).collect::<Vec<_>>()).map(Arc::new),
        };
        for (path, ts) in edits {
            if dirty.as_ref().is_some_and(|d| !d.contains(&low_slash(path))) {
                continue;
            }
            let found = crate_dir_of(&join(Style::native(), &[tree, path]));
            if found.is_empty() {
                continue;
            }
            match last_edit.iter_mut().find(|(dir, _)| *dir == found) {
                Some((_, at)) => *at = (*at).max(ts),
                None => last_edit.push((found, ts)),
            }
        }
    }
    let mine: Vec<&CheckRecord> = query.checks.iter().filter(|c| c.writer == query.writer).collect();
    last_edit
        .into_iter()
        .filter_map(|(dir, edited_at)| {
            // Reversed, so the first of equally new records wins, as a stable descending sort picks it.
            let covering = mine.iter().rev().filter(|c| covers(c, &dir)).max_by_key(|c| c.ts);
            // Anyone's passed compile that began after the edit proves it, unless this writer's own check ran later.
            let shared = query.checks.iter().filter(|c| proves(c, &dir)).filter_map(|c| c.from).filter(|&from| from >= edited_at).max();
            if shared.is_some_and(|from| covering.is_none_or(|own| own.ts < from.max(edited_at))) {
                return None;
            }
            let crate_dir = low_slash(&dir);
            match covering {
                Some(check) if check.ts >= edited_at => (!check.ok && !check.theirs).then(|| {
                    let failed = check.failed.as_ref().is_none_or(|list| list.contains(&crate_dir));
                    Unverified { crate_dir, failed, unfinished: !failed && check.unfinished }
                }),
                _ => Some(Unverified { crate_dir, failed: false, unfinished: false }),
            }
        })
        .collect()
}

/// The stop message naming each crate.
pub fn nudge_text(unverified: &[Unverified]) -> String {
    let mut lines = vec!["You edited Rust crates whose last check you cannot vouch for, and other writers share them (KIT-T1211):".to_string()];
    lines.extend(unverified.iter().map(|u| {
        let state = if u.failed {
            "your last cargo check of it FAILED"
        } else if u.unfinished {
            "your last cargo check of it did not finish (killed, timed out or its compiler died): run it again"
        } else {
            "no cargo check after your last edit of it"
        };
        format!("  {}: {state}", u.crate_dir)
    }));
    lines.push("Run `cargo check -p <crate>` for each (a foreground call), fix what it reports, then finish. A crate left not compiling blocks every other writer and the maintainer's demo.".to_string());
    lines.join("\n")
}
