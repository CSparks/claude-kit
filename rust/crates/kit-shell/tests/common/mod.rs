//! The comparison of a share's Rust functions with their JavaScript twins. A share adds `tests/compare/<share>.mjs`
//! (the functions, as `export default { name: (input, { repo }) => value }`) and `tests/compare_<share>.rs`, which
//! calls [`compare`] with the same names.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const SHOWN_PER_FUNCTION: usize = 4;

/// The repo root; `KIT_COMPARE_REPO` names it for a build from a manifest that stands elsewhere.
pub fn repo() -> PathBuf {
    if let Some(root) = std::env::var_os("KIT_COMPARE_REPO") {
        return PathBuf::from(root);
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.ancestors().nth(3).unwrap_or(manifest).to_path_buf()
}

/// The pairs where Rust is meant to answer otherwise, from `tests/compare/differences_<share>.json`:
/// `[{ "input": ..., "functions": [...], "why": ... }]`. A listed pair that agrees is as much a failure.
fn deliberate(share: &str) -> BTreeSet<(String, String)> {
    let file = repo().join(format!("rust/crates/kit-shell/tests/compare/differences_{share}.json"));
    let Ok(text) = std::fs::read_to_string(file) else { return BTreeSet::new() };
    let entries: Vec<Value> = serde_json::from_str(&text).expect("the differences file is a JSON list");
    let pairs = |entry: &Value| {
        let input = entry["input"].as_str().unwrap_or_default().to_string();
        let functions = entry["functions"].as_array().cloned().unwrap_or_default();
        functions.into_iter().map(move |f| (input.clone(), f.as_str().unwrap_or_default().to_string()))
    };
    entries.iter().flat_map(pairs).collect()
}

/// Adds each unlisted pair to the share's differences file, one input a line, with the reason `why_<share>.json` holds
/// for its function. A function with no reason there is refused.
fn accept(share: &str, unlisted: &BTreeMap<String, Vec<Value>>) {
    let folder = repo().join("rust/crates/kit-shell/tests/compare");
    let why = std::fs::read_to_string(folder.join(format!("why_{share}.json"))).expect("the reasons file");
    let why: Value = serde_json::from_str(&why).expect("an object of reasons by function");
    let mut listed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (input, function) in deliberate(share) {
        listed.entry(input).or_default().insert(function);
    }
    for (input, answers) in unlisted {
        let functions = answers.iter().filter_map(|a| a["function"].as_str().map(str::to_string));
        listed.entry(input.clone()).or_default().extend(functions);
    }
    let lines: Vec<String> = listed
        .iter()
        .map(|(input, functions)| {
            let reasons: BTreeSet<&str> =
                functions.iter().map(|f| why[f].as_str().unwrap_or_else(|| panic!("no reason for {f}"))).collect();
            let reasons: Vec<&str> = reasons.into_iter().collect();
            serde_json::json!({"input": input, "functions": functions, "why": reasons.join("; ")}).to_string()
        })
        .collect();
    let file = folder.join(format!("differences_{share}.json"));
    std::fs::write(file, format!("[\n{}\n]\n", lines.join(",\n"))).expect("the differences file");
}

/// Runs the JavaScript side once and answers each case with `rust(name, input)`; panics with the differences.
pub fn compare(share: &str, mut rust: impl FnMut(&str, &str) -> Value) {
    let mut expected_to_differ = deliberate(share);
    let mut unlisted: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut answered = BTreeSet::new();
    // `KIT_COMPARE_ANSWERS` names answers already written by `node compare/run.mjs`, for a corpus too large to make
    // and read in one go.
    let saved = std::env::var_os("KIT_COMPARE_ANSWERS").map(PathBuf::from);
    let out = saved.clone().unwrap_or_else(|| Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{share}.jsonl")));
    if saved.is_none() {
        let status = Command::new("node")
            .arg(repo().join("rust/crates/kit-shell/tests/compare/run.mjs"))
            .arg(share)
            .arg(&out)
            .status()
            .expect("node runs");
        assert!(status.success(), "the JavaScript side failed");
    }
    let file = BufReader::new(std::fs::File::open(&out).expect("its output"));
    let mut lines = file.lines().map(|l| l.expect("a line"));
    println!("{share}: {}", lines.next().unwrap_or_default());
    let mut compared = 0usize;
    let mut differences: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    for line in lines {
        let case: Value = serde_json::from_str(&line).expect("a case");
        let input = case["input"].as_str().unwrap_or_default();
        let Some(outputs) = case["outputs"].as_object() else { continue };
        seen.insert(input.to_string());
        for (name, expected) in outputs {
            answered.insert(name.clone());
            compared += 1;
            let got = rust(name, input);
            if got != *expected && !expected_to_differ.remove(&(input.to_string(), name.clone())) {
                let answers = serde_json::json!({"function": name, "js": expected, "rust": got});
                unlisted.entry(input.to_string()).or_default().push(answers);
                let entry = differences.entry(name.clone()).or_default();
                entry.0 += 1;
                if entry.1.len() < SHOWN_PER_FUNCTION {
                    entry.1.push(format!("  input {input:?}\n    js   {expected}\n    rust {got}"));
                }
            }
        }
    }
    println!("{share}: {compared} answers compared");
    // Every unlisted pair in the shape of the differences file, to be read before any of it is listed there.
    let pending: Vec<Value> =
        unlisted.iter().map(|(input, functions)| serde_json::json!({"input": input, "functions": functions})).collect();
    let pending_file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{share}-unlisted.json"));
    let pending_lines: Vec<String> = pending.iter().map(Value::to_string).collect();
    std::fs::write(&pending_file, pending_lines.join("\n")).expect("the unlisted pairs");
    println!("{share}: {} unlisted inputs in {}", pending_lines.len(), pending_file.display());
    // `KIT_COMPARE_ACCEPT` adds them to the file, once they have been read.
    if std::env::var_os("KIT_COMPARE_ACCEPT").is_some() {
        accept(share, &unlisted);
        return;
    }
    let mut report: String = differences
        .iter()
        .map(|(name, (count, shown))| format!("{name}: {count} differ\n{}\n", shown.join("\n")))
        .collect();
    // An entry whose input has left the corpus, or whose function is no longer compared, says nothing either way.
    for (input, name) in expected_to_differ.iter().filter(|(input, name)| seen.contains(input) && answered.contains(name)) {
        report.push_str(&format!("listed but not differing: {name} on {input:?}\n"));
    }
    assert!(report.is_empty(), "{report}");
}
