//! New public Rust functionality needs a covering test in its crate's `test-map.json`, and a file a crate embeds needs
//! that crate named as tested (hooks/lib/crate-coverage.mjs and crate-embeds.mjs). A changed source the map gives no
//! test is warned of, as a framework's push refuses it (KIT-T2419).

use std::collections::HashMap;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use regex::Regex;
use serde_json::Value;

use crate::docs::{changed_surfaces, crate_of, functionality};
use crate::embeds::{embedded, Embed};
use crate::push_coverage::{self, Crate};
use crate::repo::Repo;

const MAP_FILE: &str = "test-map.json";
const SHOWN: usize = 6;

pub fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

pub static TEST_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|/)tests\.rs$|_tests\.rs$"));
static NO_TEST: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\[no-test:\s*[^\]\s][^\]]*\]"));
static TESTED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\[tested:([^\]]*)\]"));
/// A test file cargo builds a target of: an integration test, or any file of the source tree.
static TARGET: LazyLock<Regex> = LazyLock::new(|| pattern(r"^src/|^tests/[^/]+(?:\.rs|/main\.rs)$"));
/// Compiled by every target, so a push asks no test of them.
const CRATE_ROOTS: [&str; 2] = ["src/lib.rs", "src/main.rs"];

fn read_map(repo: &Repo, krate: &str) -> Option<Value> {
    serde_json::from_str(&repo.read(&jspath::join(Style::Posix, &[krate, MAP_FILE]))).ok()
}

fn covering(map: &Value, rel: &str) -> Vec<String> {
    ["covers", "extra"]
        .iter()
        .filter_map(|key| map.get(key)?.get(rel)?.as_array())
        .flatten()
        .filter_map(|test| test.as_str().map(str::to_string))
        .collect()
}

fn below<'a>(krate: &str, file: &'a str) -> &'a str {
    if krate.is_empty() { file } else { file.strip_prefix(krate).and_then(|f| f.strip_prefix('/')).unwrap_or(file) }
}

fn stem(rel: &str) -> &str {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.strip_suffix(".rs").unwrap_or(name)
}

/// The cargo call that runs the tests of one crate-relative source or test file.
fn targeted_test(name: &str, rel: &str) -> String {
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        ["tests", second, ..] => format!("cargo test -p {name} --test {}", stem(second)),
        ["src", "bin", ..] => format!("cargo test -p {name} --bin {}", stem(rel)),
        _ => {
            let own = stem(rel);
            let folder = stem(rel.rsplit_once('/').map_or(".", |(dir, _)| dir));
            let module = if ["lib", "main", "mod"].contains(&own) { folder } else { own };
            format!("cargo test -p {name} --lib -- {}", if module == "src" { "<test name>" } else { module })
        }
    }
}

fn runs(repo: &Repo, found: &Embed) -> Vec<String> {
    if found.doc {
        return vec![format!("cargo test -p {} --doc", found.name)];
    }
    let rel = below(&found.krate, &found.embedder);
    let mut listed = read_map(repo, &found.krate).map(|map| covering(&map, rel)).unwrap_or_default();
    listed.retain(|test| repo.exists(&jspath::join(Style::Posix, &[&found.krate, test])));
    if listed.is_empty() {
        listed.push(rel.to_string());
    }
    let mut out: Vec<String> = listed.iter().map(|test| targeted_test(&found.name, test)).collect();
    out.dedup();
    out
}

fn capped(rows: Vec<String>) -> Vec<String> {
    let more = rows.len().saturating_sub(SHOWN);
    let mut out: Vec<String> = rows.into_iter().take(SHOWN).collect();
    if more > 0 {
        out.push(format!("  +{more} more"));
    }
    out
}

fn untested_embeds(repo: &Repo, files: &[String], message: &str) -> Option<String> {
    let tested: Vec<&str> = TESTED
        .captures_iter(message)
        .filter_map(|c| c.get(1))
        .flat_map(|m| m.as_str().split(|c: char| c.is_whitespace() || c == ','))
        .collect();
    let mut untested = embedded(repo, files);
    untested.retain(|e| !tested.contains(&e.name.as_str()));
    if untested.is_empty() {
        return None;
    }
    let mut crates: Vec<&str> = Vec::new();
    let mut commands: Vec<String> = Vec::new();
    for found in &untested {
        if !crates.contains(&found.name.as_str()) {
            crates.push(&found.name);
        }
        for run in runs(repo, found) {
            if !commands.contains(&run) {
                commands.push(run);
            }
        }
    }
    let mut lines = vec!["this commit changes files that Rust source embeds, so the embedding crate is touched too:".to_string()];
    lines.extend(capped(untested.iter().map(|e| format!("  {}  is embedded by {} (crate {})", e.file, e.embedder, e.name)).collect()));
    lines.push("Run the tests of the embedding crate:".to_string());
    lines.extend(capped(commands.iter().map(|run| format!("  {run}")).collect()));
    lines.push(format!("then say so in the message: [tested: {}]", crates.join(", ")));
    lines.push("A change that needs no test says so instead: [no-test: <reason>].".to_string());
    Some(lines.join("\n"))
}

fn uncovered(repo: &Repo, files: &[String], staged: bool) -> Option<String> {
    // A crate with no map is not judged, so no git is asked about its files.
    let mapped: Vec<String> =
        files.iter().filter(|f| f.ends_with(".rs") && crate_of(repo, f).is_some_and(|k| read_map(repo, &k).is_some())).cloned().collect();
    let grown = |before: &str, after: &str| !functionality(after).is_subset(&functionality(before));
    let mut bare: Vec<(String, String, bool)> = Vec::new();
    for (krate, file) in changed_surfaces(repo, &mapped, staged, grown) {
        let Some(map) = read_map(repo, &krate) else { continue };
        let tests = covering(&map, below(&krate, &file));
        if !tests.iter().any(|test| repo.exists(&jspath::join(Style::Posix, &[&krate, test]))) {
            bare.push((krate, file, !tests.is_empty()));
        }
    }
    if bare.is_empty() {
        return None;
    }
    let mut crates: Vec<&str> = Vec::new();
    for (krate, _, _) in &bare {
        let name = if krate.is_empty() { "." } else { krate };
        if !crates.contains(&name) {
            crates.push(name);
        }
    }
    let mut lines = vec![format!("this commit adds public functionality with no covering test in its crate's map ({MAP_FILE}):")];
    lines.extend(capped(
        bare.iter()
            .map(|(_, file, listed)| format!("  {file}  {}", if *listed { "(the map lists tests that no longer exist)" } else { "(no map entry)" }))
            .collect(),
    ));
    let regenerate: Vec<String> = crates.iter().map(|c| format!("node scripts/gate/crate-map.mjs {c}")).collect();
    lines.push("Add a test that covers it (a #[cfg(test)] module in the file, <file>_tests.rs beside it, or a tests/<name>.rs naming the module),".to_string());
    lines.push(format!("then regenerate the map and stage it: {}", regenerate.join(" && ")));
    lines.push("A change that needs no test says so in the message: [no-test: <reason>].".to_string());
    Some(lines.join("\n"))
}

/// Whether the push finds a test of `rel`, a file of the crate; `None` where nothing judges the crate. `read` holds the crates
/// read so far.
fn has_test(repo: &Repo, krate: &str, rel: &str, read: &mut HashMap<String, Crate>) -> Option<bool> {
    let map = read_map(repo, krate);
    let is_mapped = map.as_ref().is_some_and(|map| covering(map, rel).iter().any(|test| TARGET.is_match(test)));
    if !push_coverage::judges(repo, krate) {
        return map.map(|_| is_mapped);
    }
    let is_listed = map.as_ref().is_some_and(|map| map["covers"].get(rel).is_some());
    Some(is_mapped || (!is_listed && read.entry(krate.to_string()).or_insert_with(|| Crate::read(repo.path(krate))).covers(rel)))
}

/// The warning naming each changed source that no test target covers.
pub fn untested_changes(repo: &Repo, changed: &[String], message: &str, excluded: &dyn Fn(&str) -> bool) -> Option<String> {
    if NO_TEST.is_match(message) {
        return None;
    }
    let mut read = HashMap::new();
    let bare = |file: &&String| {
        if !file.ends_with(".rs") || TEST_FILE.is_match(file) || excluded(file) || !repo.exists(file) {
            return false;
        }
        let Some(krate) = crate_of(repo, file) else { return false };
        let rel = below(&krate, file);
        rel.starts_with("src/") && !CRATE_ROOTS.contains(&rel) && has_test(repo, &krate, rel, &mut read) == Some(false)
    };
    let found: Vec<String> = changed.iter().filter(bare).map(|file| format!("  {file}")).collect();
    if found.is_empty() {
        return None;
    }
    let mut lines = vec!["warning (crate-test-coverage): these have no covering test, so the push will be refused:".to_string()];
    lines.extend(capped(found));
    lines.push("Before the push, for each: a #[cfg(test)] module in it, <file>_tests.rs beside it, or a tests/<name>.rs that names its module".to_string());
    lines.push(format!("(crate::<module>::, not a glob import). A test that covers it unnamed goes under \"extra\" in the crate's {MAP_FILE}. Then regenerate"));
    lines.push("the map: node scripts/gate/crate-map.mjs <crate dir>. No test needed: [no-test: <reason>] in every commit message of the file.".to_string());
    Some(lines.join("\n"))
}

pub fn violation(repo: &Repo, changed: &[String], staged: bool, message: &str, excluded: &dyn Fn(&str) -> bool) -> Option<String> {
    if NO_TEST.is_match(message) {
        return None;
    }
    let files: Vec<String> = changed.iter().filter(|f| !excluded(f)).cloned().collect();
    let sources: Vec<String> = files.iter().filter(|f| f.ends_with(".rs") && !TEST_FILE.is_match(f)).cloned().collect();
    let problems: Vec<String> =
        [uncovered(repo, &sources, staged), untested_embeds(repo, &files, message)].into_iter().flatten().collect();
    (!problems.is_empty()).then(|| problems.join("\n\n"))
}
