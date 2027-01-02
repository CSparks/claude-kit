//! Writing the marker of a failed check, attributed to whoever's edit made the crate stop compiling: a writer who edited
//! it since it last compiled. With several of those the marker lists them and names none, since where an error shows
//! does not prove which edit caused it. Those who edited the failing file are listed apart: it is theirs to look at first.

use std::collections::{BTreeSet, HashMap};

use kit_base::jspath::{join, Style};
use kit_broker::slots::cargo_scope_dirs::in_scope;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::tickets::js_text::iso_string;
use kit_store::tool_writes::writer_id;
use serde_json::Value;

use super::{errors, file_hash, first_error, Marker, Markers, Writers};
use crate::crate_checks::{committed_since, crate_dir_of, last_compiled, read_checks, uncommitted_files};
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

/// The targets cargo's closing lines name, of whichever crate.
fn failed_targets(output: &str) -> Vec<String> {
    let target = lazy!(r"could not compile `[^`]+` \(([^)]*)\)");
    target.captures_iter(output).map(|c| c[1].to_string()).collect()
}

/// Whether a passing check, whatever targets it built, proved the failed code compiled: cargo names the library among
/// the failed targets, or names no target and every failing file of the crate is the library's.
fn library_broke(failure: &Failure, crate_dir: &str) -> bool {
    let under_src = format!("{}/src/", lower(crate_dir));
    let targets = failed_targets(failure.output);
    let of_crate = failure.files.iter().filter(|f| lower(&crate_dir_of(f)) == lower(crate_dir));
    targets.iter().any(|t| t == "lib") || targets.is_empty() && of_crate.into_iter().all(|f| lower(f).starts_with(&under_src))
}

/// Whether an edit of `rel` can break a build of the checked folders.
fn compiles(rel: &str, lib_only: bool) -> bool {
    let path = format!("/{}", rel.to_lowercase());
    let in_src = path.contains("/src/");
    let beside = !in_src && BESIDE_THE_LIB.iter().any(|dir| path.contains(&format!("/{dir}/")));
    (in_src || path.ends_with(".rs") || path.ends_with("/cargo.toml")) && !(lib_only && beside)
}

/// Whom a failure is put on.
#[derive(Default)]
struct Blamed {
    writer: String,
    candidates: Vec<String>,
    editors: Vec<String>,
}

impl Blamed {
    fn by(marker: &Marker) -> Blamed {
        Blamed { writer: marker.writer.clone(), candidates: marker.candidates.clone(), editors: marker.editors.clone() }
    }
}

/// The writers whose edits can have broken `crate_dir`, those of them who edited its failing files, and whether a lone one
/// of them certainly broke it. They are those
/// recorded since it last compiled, or, with no such pass on record, those holding uncommitted edits. A pass proves
/// nothing of tests and examples, so a failure of theirs alone also counts who holds the failing files.
fn breakers(by: &Writers, failure: &Failure, tree: &str, crate_dir: &str) -> (Vec<String>, Vec<String>, bool) {
    let library = library_broke(failure, crate_dir);
    let since = last_compiled(&read_checks(by.turns, tree, by.env), crate_dir);
    let scope: Vec<&str> = failure.scope.iter().map(String::as_str).chain([crate_dir]).collect();
    let failing: Vec<String> = failure.files.iter().map(|f| lower(f)).collect();
    // A file of no crate, which one of them takes in by its path, is the failed crate's.
    let here = |file: &String| Some(lower(&crate_dir_of(file))).is_some_and(|of| of.is_empty() || of == lower(crate_dir));
    let failing_here: Vec<String> = failure.files.iter().filter(|f| here(f)).map(|f| lower(f)).collect();
    let (mut found, mut only_sent, mut authors, mut editors) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for checkout in failure.trees {
        let dirty = if since.is_none() || !library { uncommitted_files(checkout, by.env) } else { None };
        let mut on_disk: HashMap<String, String> = HashMap::new();
        for entry in by.turns.read_records(checkout, "toolwrites") {
            let (Some(writer), Some(path)) = (entry["w"].as_str().filter(|w| !w.is_empty()), entry["p"].as_str()) else {
                continue;
            };
            let at = entry["ts"].as_f64().unwrap_or(0.0) as i64;
            let file = join(Style::native(), &[checkout, path]);
            let recent = since.is_none_or(|pass| at > pass && at <= failure.now_ms);
            let is_failing = failing.contains(&lower(&file));
            if is_failing && committed_since(checkout, path, at, by.env) {
                continue;
            }
            let author = !library && is_failing;
            let held = dirty.as_ref().is_none_or(|d| d.contains(&lower(path)));
            let counted = (recent && (since.is_some() || held) || author && held) && compiles(&slashed(path), library);
            if !counted || !(author || in_scope(&file, &scope)) {
                continue;
            }
            // An edit sent and never confirmed counts only when its bytes are the file's: a refused one changed nothing.
            let landed = confirmed(&entry)
                || entry["h"].as_str().is_some_and(|hash| on_disk.entry(path.to_string()).or_insert_with(|| content_hash_of(checkout, path)) == hash);
            if landed {
                found.insert(writer.to_string());
                if failing_here.contains(&lower(&file)) {
                    editors.insert(writer.to_string());
                }
                if author {
                    authors.insert(writer.to_string());
                }
            } else if since.is_none() {
                only_sent.insert(writer.to_string());
            }
        }
    }
    // With no pass to date the break from and no edit known to have landed, the edits sent are all there is to go by.
    let found = if found.is_empty() { only_sent } else { found };
    let sure = library || since.is_none() || found.iter().all(|w| authors.contains(w));
    (found.into_iter().collect(), editors.into_iter().collect(), sure)
}

fn label_of(by: &Writers, tree: &str, writer: &str, now_ms: i64) -> String {
    let claimants = by.holders.live_claimants(tree, now_ms, false).unwrap_or_default();
    let text = |e: &serde_json::Map<String, Value>, key: &str| e.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    claimants
        .iter()
        .find(|c| writer_id(&text(c, "session"), &text(c, "agent")) == writer)
        .map_or_else(String::new, |c| text(c, "label"))
}

/// An error line without the line and column of its site, which other edits shift: at its end, or leading it in the
/// short format.
fn what_and_where(error: &str) -> String {
    lazy!(r":[0-9]+:[0-9]+(\)$|: )").replace_all(error, "$1").into_owned()
}

/// Who the marker names. An error the crate already showed keeps the names of the failure that found it: whoever edits a
/// broken crate afterwards did not break it.
fn attributed(by: &Writers, failure: &Failure, tree: &str, crate_dir: &str, before: Option<&Marker>, error: &str) -> Blamed {
    let known = before.filter(|m| !m.writer.is_empty() || !m.candidates.is_empty());
    let now = what_and_where(error);
    if let Some(known) = known.filter(|m| error.is_empty() || std::iter::once(&m.error).chain(&m.others).any(|e| what_and_where(e) == now)) {
        return Blamed::by(known);
    }
    let (mut found, editors, sure) = breakers(by, failure, tree, crate_dir);
    match found.len() {
        0 => known.map_or_else(Blamed::default, Blamed::by),
        1 if sure => Blamed { writer: found.remove(0), ..Blamed::default() },
        _ => Blamed { writer: String::new(), candidates: found, editors },
    }
}

/// The markers this failure wrote or refreshed.
pub fn mark_broken(markers: &Markers, failure: &Failure, by: &Writers) -> Vec<Marker> {
    let error = first_error(failure.output);
    let at = iso_string(failure.now_ms);
    let mut written: Vec<Marker> = Vec::new();
    let of_files: Vec<(&str, String)> = failure.files.iter().map(|file| (file.as_str(), crate_dir_of(file))).collect();
    let of_none = of_files.iter().find(|(_, crate_dir)| crate_dir.is_empty()).map_or("", |(file, _)| file);
    let sites = of_files.iter().cloned().chain(failure.crates.iter().map(|c| (of_none, c.clone())));
    for (file, crate_dir) in sites {
        let manifest = join(Style::native(), &[&crate_dir, "Cargo.toml"]);
        let tree = (failure.tree_of)(if file.is_empty() { &manifest } else { file });
        let inside = failure.trees.iter().any(|t| lower(&crate_dir).starts_with(&lower(t)));
        if tree.is_empty() || crate_dir.is_empty() || !inside || written.iter().any(|m| m.crate_dir == crate_dir) {
            continue;
        }
        let before = Markers::read_marker(&markers.file_of(&crate_dir));
        let Blamed { writer, candidates, editors } = attributed(by, failure, &tree, &crate_dir, before.as_ref(), &error);
        let same = before.as_ref().filter(|m| m.writer == writer && m.candidates == candidates && m.error == error);
        let told = same.map_or_else(Vec::new, |m| m.told.clone());
        // Output that names no error at all says nothing about where the known one is.
        let (site, hash) = match &before {
            Some(known) if file.is_empty() && error.is_empty() => (known.file.clone(), known.hash.clone()),
            _ => (slashed(file), file_hash(file)),
        };
        let targets = failed_targets(failure.output);
        // The same failure, read from output a filter took cargo's closing line from.
        let known = before.as_ref().filter(|m| targets.is_empty() && m.error == error).map(|m| m.targets.clone());
        let marker = Marker {
            targets: known.unwrap_or(targets),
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
            editors,
            told,
        };
        markers.write_marker(&marker);
        written.push(marker);
    }
    written
}
