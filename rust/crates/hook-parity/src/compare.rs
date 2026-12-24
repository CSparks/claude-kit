//! The two runs of one case and their differences.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::process::{Command, Stdio};

use hook_core::Check;
use serde_json::{json, Value};

use crate::rust_side::run_rust;
use crate::side::{kit_root, Side};
use crate::Outcome;

/// Files only the launcher writes: which hooks ran and what was refused. A check does neither, the service will. They
/// are listed in the report and not compared.
const LAUNCHER_FILES: &[&str] = &["reap/gate-strictness.jsonl", "state/gate-heartbeats/"];
const ABSENT: &str = "<absent>";

const DIFFERENCES: &str = r#"
  import { readFileSync } from 'node:fs';
  const { differences } = await import('./hooks/shell-checks-harness.mjs');
  const { cleanup } = await import('./hooks/test-harness.mjs');
  const { a, b, sides } = JSON.parse(readFileSync(0, 'utf8'));
  process.stdout.write(JSON.stringify(differences(a, b, sides)));
  cleanup();
"#;

#[derive(Debug)]
pub struct Report {
    pub javascript: Outcome,
    pub rust: Outcome,
    /// The first differing status, line or file, `None` when the two agree.
    pub first_difference: Option<String>,
    /// Files the launcher wrote that are not compared.
    pub launcher_only: Vec<String>,
}

type Files = BTreeMap<String, String>;

/// The files a run created, changed or removed, with their text now.
fn written(before: &Files, after: &Files) -> Files {
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    names
        .into_iter()
        .filter(|name| before.get(*name) != after.get(*name))
        .map(|name| (name.clone(), after.get(name).map_or_else(|| "<removed>".to_string(), Clone::clone)))
        .collect()
}

fn row(label: String, text: &str) -> Value {
    json!({ "script": label, "status": 0, "stdout": text, "stderr": "" })
}

fn add_lines(label: &str, a: &str, b: &str, rows: &mut (Vec<Value>, Vec<Value>)) {
    let a: Vec<&str> = a.split('\n').collect();
    let b: Vec<&str> = b.split('\n').collect();
    for i in 0..a.len().max(b.len()) {
        let name = format!("{label} line {}", i + 1);
        rows.0.push(row(name.clone(), a.get(i).copied().unwrap_or(ABSENT)));
        rows.1.push(row(name, b.get(i).copied().unwrap_or(ABSENT)));
    }
}

fn first_difference(sides: [&Side; 2], outcomes: [&Outcome; 2], files: [&Files; 2]) -> Option<String> {
    let [js, rs] = outcomes;
    if js.status != rs.status {
        return Some(format!("exit status: {} / {}\n{}\n{}", js.status, rs.status, js.stderr, rs.stderr));
    }
    let mut rows = (Vec::new(), Vec::new());
    add_lines("stdout", &js.stdout, &rs.stdout, &mut rows);
    add_lines("stderr", &js.stderr, &rs.stderr, &mut rows);
    let names: BTreeSet<&String> = files[0].keys().chain(files[1].keys()).collect();
    for name in names {
        let text = |side: usize| files[side].get(name).map_or(ABSENT, String::as_str);
        add_lines(name, text(0), text(1), &mut rows);
    }
    let places: Vec<Value> = sides.iter().map(|s| json!({ "repo": s.repo, "store": s.store, "dir": s.dir })).collect();
    let mut child = Command::new("node")
        .args(["--input-type=module", "-e", DIFFERENCES])
        .current_dir(kit_root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("node");
    let input = json!({ "a": rows.0, "b": rows.1, "sides": places }).to_string();
    child.stdin.take().expect("stdin").write_all(input.as_bytes()).expect("rows");
    let done = child.wait_with_output().expect("comparison");
    assert!(done.status.success(), "the comparison failed");
    let found: Vec<String> = serde_json::from_slice(&done.stdout).expect("differences");
    found.into_iter().next()
}

/// Compares `hooks/<check name>.mjs` with `check`. `seed` prepares each fixture alike; `payload` names its paths.
pub fn compare(check: &dyn Check, seed: impl Fn(&Side), payload: impl Fn(&Side) -> Value) -> Report {
    let script = format!("{}.mjs", check.name());
    let sides = [Side::new("js"), Side::new("rs")];
    sides.iter().for_each(&seed);
    let before = [sides[0].files(), sides[1].files()];
    let javascript = sides[0].run_js(&script, &payload(&sides[0]));
    let ours = run_rust(check, &payload(&sides[1]), &sides[1]);
    let mut js_files = written(&before[0], &sides[0].files());
    let rust_files = written(&before[1], &sides[1].files());
    let launcher_only: Vec<String> = js_files
        .keys()
        .filter(|name| LAUNCHER_FILES.iter().any(|p| name.starts_with(p)) && !rust_files.contains_key(*name))
        .cloned()
        .collect();
    js_files.retain(|name, _| !launcher_only.contains(name));
    let first_difference = first_difference([&sides[0], &sides[1]], [&javascript, &ours], [&js_files, &rust_files]);
    Report { javascript, rust: ours, first_difference, launcher_only }
}
