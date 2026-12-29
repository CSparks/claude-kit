//! Writing the marker of a failed check, attributed to the writer whose edit is on disk in the failing file.

use std::collections::HashSet;

use kit_base::jspath::{join, Style};
use kit_shell::inert::guard::relative;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::tickets::js_text::iso_string;
use kit_store::tool_writes::writer_id;
use serde_json::Value;

use super::{errors, file_hash, first_error, Marker, Markers, Writers};
use crate::crate_checks::{crate_dir_of, uncommitted_files};
use crate::pattern::slashed;

/// What a failed check reports.
pub struct Failure<'a> {
    pub output: &'a str,
    /// Absolute paths of the files its errors name.
    pub files: &'a [String],
    /// Crate folders it names besides.
    pub crates: &'a [String],
    pub checker: Option<&'a str>,
    /// Only a crate inside one of these checkouts is marked.
    pub trees: &'a [String],
    /// The git root of a file.
    pub tree_of: &'a dyn Fn(&str) -> String,
    pub now_ms: i64,
}

fn newest<'a>(entries: impl Iterator<Item = &'a Value>) -> Option<&'a Value> {
    let ts = |e: &Value| e["ts"].as_f64().unwrap_or(0.0);
    entries.fold(None, |best, e| match best {
        Some(best) if ts(e) < ts(best) => Some(best),
        _ => Some(e),
    })
}

fn writer_of(entry: Option<&Value>) -> String {
    entry.and_then(|e| e["w"].as_str()).unwrap_or("").to_string()
}

fn confirmed(entry: &Value) -> bool {
    entry["c"].as_bool() == Some(true) || entry["c"].as_i64().is_some_and(|c| c != 0)
}

/// The writer of the failing file: an entry whose recorded hash is the file's hash now, else its newest confirmed
/// entry, else its newest. A file no writer edited (or none named) is the crate's when exactly one writer holds
/// uncommitted edits in it; with several the failure is unattributed.
fn last_writer_of(by: &Writers, tree: &str, crate_dir: &str, file: &str) -> String {
    let entries: Vec<Value> = by
        .turns
        .read_records(tree, "toolwrites")
        .into_iter()
        .filter(|e| e["w"].as_str().is_some_and(|w| !w.is_empty()))
        .collect();
    let rel = if file.is_empty() { String::new() } else { slashed(&relative(tree, file)) };
    let own: Vec<&Value> = entries.iter().filter(|e| !rel.is_empty() && e["p"].as_str() == Some(&rel)).collect();
    if !own.is_empty() {
        let disk = content_hash_of(tree, &rel);
        let on_disk = newest(own.iter().copied().filter(|e| e["h"].as_str() == Some(&disk)));
        let entry = on_disk
            .or_else(|| newest(own.iter().copied().filter(|e| confirmed(e))))
            .or_else(|| newest(own.iter().copied()));
        return writer_of(entry);
    }
    let prefix = format!("{}/", slashed(&relative(tree, crate_dir)));
    let dirty = uncommitted_files(tree, by.env);
    let holders: HashSet<&str> = entries
        .iter()
        .filter(|e| {
            let path = slashed(e["p"].as_str().unwrap_or(""));
            path.to_lowercase().ends_with(".rs")
                && path.starts_with(&prefix)
                && dirty.as_ref().is_none_or(|d| d.contains(&path.to_lowercase()))
        })
        .filter_map(|e| e["w"].as_str())
        .collect();
    let mut holders = holders.into_iter();
    match (holders.next(), holders.next()) {
        (Some(only), None) => only.to_string(),
        _ => String::new(),
    }
}

fn label_of(by: &Writers, tree: &str, writer: &str, now_ms: i64) -> String {
    let claimants = by.holders.live_claimants(tree, now_ms, false).unwrap_or_default();
    let text = |e: &serde_json::Map<String, Value>, key: &str| e.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    claimants
        .iter()
        .find(|c| writer_id(&text(c, "session"), &text(c, "agent")) == writer)
        .map_or_else(String::new, |c| text(c, "label"))
}

/// The markers this failure wrote or refreshed.
pub fn mark_broken(markers: &Markers, failure: &Failure, by: &Writers) -> Vec<Marker> {
    let error = first_error(failure.output);
    let at = iso_string(failure.now_ms);
    let lower = |p: &str| slashed(p).to_lowercase();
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
        let mut writer = last_writer_of(by, &tree, &crate_dir, file);
        if writer.is_empty() {
            writer = before.as_ref().map_or_else(String::new, |m| m.writer.clone());
        }
        let same = before.as_ref().filter(|m| m.writer == writer && m.error == error);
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
            told,
        };
        markers.write_marker(&marker);
        written.push(marker);
    }
    written
}
