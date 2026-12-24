//! A pair of fixtures, the two runs of one case in them and their differences.

use std::collections::{BTreeMap, BTreeSet};

use hook_core::Check;
use serde_json::{json, Value};

use crate::differences::{judge, listed};
use crate::node::node;
use crate::rust_side::run_rust;
use crate::side::Side;
use crate::Outcome;

/// Files only the launcher writes: which hooks ran and what was refused. A check does neither, the service will. They
/// are listed in the report and not compared.
const LAUNCHER_FILES: &[&str] = &["reap/gate-strictness.jsonl", "state/gate-heartbeats/"];
const ABSENT: &str = "<absent>";

const DIFFERENCES: &str = r#"
  const { differences } = await import('./hooks/shell-checks-harness.mjs');
  const { cleanup } = await import('./hooks/test-harness.mjs');
  print(differences(input.a, input.b, input.sides));
  cleanup();
"#;

#[derive(Debug)]
pub struct Report {
    pub javascript: Outcome,
    pub rust: Outcome,
    /// The first differing status, line or file, `None` when the two agree.
    pub first_difference: Option<String>,
    /// `Ok` when the two agree, or differ as `differences.json` lists for this case.
    pub verdict: Result<(), String>,
    /// Files the launcher wrote that are not compared.
    pub launcher_only: Vec<String>,
}

impl Report {
    pub fn assert_passes(&self) {
        if let Err(why) = &self.verdict {
            panic!("{why}");
        }
    }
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

fn first_difference(sides: &[Side; 2], outcomes: [&Outcome; 2], files: [&Files; 2]) -> Option<String> {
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
    if rows.0 == rows.1 {
        return None;
    }
    let places: Vec<Value> = sides.iter().map(|s| json!({ "repo": s.repo, "store": s.store, "dir": s.dir })).collect();
    let found = node(DIFFERENCES, &json!({ "a": rows.0, "b": rows.1, "sides": places }));
    found.get(0).map(|first| first.as_str().unwrap_or_default().to_string())
}

/// The two fixtures of a case. State a run leaves stays for the next, so a call's before and after events share one.
pub struct Pair {
    pub sides: [Side; 2],
}

impl Pair {
    /// `seed` prepares each fixture alike.
    pub fn new(seed: impl Fn(&Side)) -> Pair {
        let sides = [Side::new("js"), Side::new("rs")];
        sides.iter().for_each(seed);
        Pair { sides }
    }

    /// Compares `hooks/<check name>.mjs` with `check`; `payload` names each fixture's paths.
    pub fn compare(&self, check: &dyn Check, payload: impl Fn(&Side) -> Value) -> Report {
        let sides = &self.sides;
        let script = format!("{}.mjs", check.name());
        let before = [sides[0].files(), sides[1].files()];
        let javascript = sides[0].run_js(&script, &payload(&sides[0]));
        let asked = payload(&sides[1]);
        let rust = run_rust(check, &asked, &sides[1]);
        let mut js_files = written(&before[0], &sides[0].files());
        let rust_files = written(&before[1], &sides[1].files());
        let launcher_only: Vec<String> = js_files
            .keys()
            .filter(|name| LAUNCHER_FILES.iter().any(|p| name.starts_with(p)) && !rust_files.contains_key(*name))
            .cloned()
            .collect();
        js_files.retain(|name, _| !launcher_only.contains(name));
        let first_difference = first_difference(sides, [&javascript, &rust], [&js_files, &rust_files]);
        let verdict = judge(&listed(), check.name(), &asked, first_difference.as_deref(), &javascript, &rust);
        Report { javascript, rust, first_difference, verdict, launcher_only }
    }
}

/// One case in a fresh pair.
pub fn compare(check: &dyn Check, seed: impl Fn(&Side), payload: impl Fn(&Side) -> Value) -> Report {
    Pair::new(seed).compare(check, payload)
}

/// Runs every case `differences.json` lists for `check`, so no entry goes unmeasured.
pub fn compare_listed(check: &dyn Check, seed: impl Fn(&Side)) -> Vec<Report> {
    listed()
        .into_iter()
        .filter(|d| d.check == check.name())
        .map(|d| {
            compare(check, &seed, |side| {
                let mut payload = json!({ "session_id": "parity", "cwd": side.repo });
                if let (Some(payload), Some(input)) = (payload.as_object_mut(), d.input.as_object()) {
                    payload.extend(input.clone());
                }
                payload
            })
        })
        .collect()
}
