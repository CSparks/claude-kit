//! Writing the marker of a failed check, attributed to whoever's edit made the crate stop compiling: a writer who edited
//! it since it last compiled. With several of those the marker lists them and names none, since where an error shows
//! says nothing about which edit caused it.

use std::collections::{BTreeSet, HashMap};

use kit_base::jspath::{join, Style};
use kit_broker::slots::cargo_scope_dirs::in_scope;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::tickets::js_text::iso_string;
use kit_store::tool_writes::writer_id;
use serde_json::Value;

use super::{errors, file_hash, first_error, Marker, Markers, Writers};
use crate::crate_checks::{crate_dir_of, last_compiled, read_checks, uncommitted_files};
use crate::pattern::{lazy, slashed};

/// What a failed check reports.
pub struct Failure<'a> {
    pub output: &'a str,
    /// Absolute paths of the files its errors name.
    pub files: &'a [String],
    /// Crate folders it names besides.
    pub crates: &'a [String],
    /// The folders the check compiles: an edit under one of them can have caused its errors.
    pub scope: &'a [String],
    pub checker: Option<&'a str>,
    /// Only a crate inside one of these checkouts is marked, and their edit records are read.
    pub trees: &'a [String],
    /// The git root of a file.
    pub tree_of: &'a dyn Fn(&str) -> String,
    pub now_ms: i64,
}

/// Cargo targets whose sources a library does not compile.
const BESIDE_THE_LIB: [&str; 3] = ["tests", "examples", "benches"];

fn lower(path: &str) -> String {
    slashed(path).to_lowercase()
}

fn confirmed(entry: &Value) -> bool {
    entry["c"].as_bool() == Some(true) || entry["c"].as_i64().is_some_and(|c| c != 0)
}

/// Whether the failure is of libraries alone: every failed target cargo names, and every failing file of the crate. Only
/// then does a passing check, whatever targets it built, prove the failed code compiled.
fn library_only(failure: &Failure, crate_dir: &str) -> bool {
    let target = lazy!(r"could not compile `[^`]+` \(([^)]*)\)");
    let under_src = format!("{}/src/", lower(crate_dir));
    target.captures_iter(failure.output).all(|c| &c[1] == "lib")
        && failure.files.iter().filter(|f| lower(&crate_dir_of(f)) == lower(crate_dir)).all(|f| lower(f).starts_with(&under_src))
}

/// Whether an edit of `rel` can break a build of the checked folders.
fn compiles(rel: &str, lib_only: bool) -> bool {
    let path = format!("/{}", rel.to_lowercase());
    let in_src = path.contains("/src/");
    let beside = !in_src && BESIDE_THE_LIB.iter().any(|dir| path.contains(&format!("/{dir}/")));
    (in_src || path.ends_with(".rs") || path.ends_with("/cargo.toml")) && !(lib_only && beside)
}

/// The writers whose edits can have broken `crate_dir`: those recorded since it last compiled, or, with no such pass on
/// record, those holding uncommitted edits.
fn breakers(by: &Writers, failure: &Failure, tree: &str, crate_dir: &str) -> Vec<String> {
    let lib_only = library_only(failure, crate_dir);
    let since = lib_only.then(|| last_compiled(&read_checks(by.turns, tree, by.env), crate_dir)).flatten();
    let scope: Vec<&str> = failure.scope.iter().map(String::as_str).chain([crate_dir]).collect();
    let mut found = BTreeSet::new();
    let mut only_sent = BTreeSet::new();
    for checkout in failure.trees {
        let dirty = if since.is_none() { uncommitted_files(checkout, by.env) } else { None };
        let mut on_disk: HashMap<String, String> = HashMap::new();
        for entry in by.turns.read_records(checkout, "toolwrites") {
            let (Some(writer), Some(path)) = (entry["w"].as_str().filter(|w| !w.is_empty()), entry["p"].as_str()) else {
                continue;
            };
            let at = entry["ts"].as_f64().unwrap_or(0.0) as i64;
            let in_time = since.is_none_or(|pass| at > pass && at <= failure.now_ms);
            let held = dirty.as_ref().is_none_or(|d| d.contains(&lower(path)));
            if !in_time || !held || !compiles(&slashed(path), lib_only) || !in_scope(&join(Style::native(), &[checkout, path]), &scope) {
                continue;
            }
            // An edit sent and never confirmed counts only when its bytes are the file's: a refused one changed nothing.
            let landed = confirmed(&entry)
                || entry["h"].as_str().is_some_and(|hash| on_disk.entry(path.to_string()).or_insert_with(|| content_hash_of(checkout, path)) == hash);
            if landed {
                found.insert(writer.to_string());
            } else if since.is_none() {
                only_sent.insert(writer.to_string());
            }
        }
    }
    // With no pass to date the break from and no edit known to have landed, the edits sent are all there is to go by.
    let found = if found.is_empty() { only_sent } else { found };
    found.into_iter().collect()
}

fn label_of(by: &Writers, tree: &str, writer: &str, now_ms: i64) -> String {
    let claimants = by.holders.live_claimants(tree, now_ms, false).unwrap_or_default();
    let text = |e: &serde_json::Map<String, Value>, key: &str| e.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    claimants
        .iter()
        .find(|c| writer_id(&text(c, "session"), &text(c, "agent")) == writer)
        .map_or_else(String::new, |c| text(c, "label"))
}

/// An error line without the line and column of its site, which other edits shift.
fn what_and_where(error: &str) -> String {
    lazy!(r":[0-9]+:[0-9]+\)$").replace(error, ")").into_owned()
}

/// Who the marker names. An error the crate already showed keeps the names of the failure that found it: whoever edits a
/// broken crate afterwards did not break it.
fn attributed(by: &Writers, failure: &Failure, tree: &str, crate_dir: &str, before: Option<&Marker>, error: &str) -> (String, Vec<String>) {
    let kept = |m: &Marker| (m.writer.clone(), m.candidates.clone());
    let known = before.filter(|m| !m.writer.is_empty() || !m.candidates.is_empty());
    let now = what_and_where(error);
    if let Some(known) = known.filter(|m| error.is_empty() || std::iter::once(&m.error).chain(&m.others).any(|e| what_and_where(e) == now)) {
        return kept(known);
    }
    let mut found = breakers(by, failure, tree, crate_dir);
    match found.len() {
        0 => known.map_or_else(Default::default, kept),
        1 => (found.remove(0), Vec::new()),
        _ => (String::new(), found),
    }
}

/// The markers this failure wrote or refreshed.
pub fn mark_broken(markers: &Markers, failure: &Failure, by: &Writers) -> Vec<Marker> {
    let error = first_error(failure.output);
    let at = iso_string(failure.now_ms);
    let mut written: Vec<Marker> = Vec::new();
    let sites = failure
        .files
        .iter()
        .map(|file| (file.as_str(), crate_dir_of(file)))
        .chain(failure.crates.iter().map(|c| ("", c.clone())));
    for (file, crate_dir) in sites {
        let manifest = join(Style::native(), &[&crate_dir, "Cargo.toml"]);
        let tree = (failure.tree_of)(if file.is_empty() { &manifest } else { file });
        let inside = failure.trees.iter().any(|t| lower(&crate_dir).starts_with(&lower(t)));
        if tree.is_empty() || crate_dir.is_empty() || !inside || written.iter().any(|m| m.crate_dir == crate_dir) {
            continue;
        }
        let before = Markers::read_marker(&markers.file_of(&crate_dir));
        let (writer, candidates) = attributed(by, failure, &tree, &crate_dir, before.as_ref(), &error);
        let same = before.as_ref().filter(|m| m.writer == writer && m.candidates == candidates && m.error == error);
        let told = same.map_or_else(Vec::new, |m| m.told.clone());
        // Output that names no error at all says nothing about where the known one is.
        let (site, hash) = match &before {
            Some(known) if file.is_empty() && error.is_empty() => (known.file.clone(), known.hash.clone()),
            _ => (slashed(file), file_hash(file)),
        };
        let marker = Marker {
            file: site,
            hash,
            label: if writer.is_empty() { String::new() } else { label_of(by, &tree, &writer, failure.now_ms) },
            since: before.as_ref().filter(|m| !m.since.is_empty()).map_or_else(|| at.clone(), |m| m.since.clone()),
            checked_at: at.clone(),
            checker: failure.checker.map(str::to_string),
            crate_dir,
            tree,
            error: error.clone(),
            others: errors(failure.output).into_iter().skip(1).collect(),
            writer,
            candidates,
            told,
        };
        markers.write_marker(&marker);
        written.push(marker);
    }
    written
}
