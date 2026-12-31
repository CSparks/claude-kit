//! Runs the same events through a JavaScript hook and its port, each in a fixture of its own, and compares what each
//! answered and left behind with the fixture's folder name, hashed names and times taken out. hook-parity pairs written
//! files by name, and a name keyed on the repo holds the fixture's folder, so it cannot pair those itself.
//!
//! A test of another crate takes it with `#[path = "../../hook-edit-rules/tests/compare/mod.rs"] mod compare;`.

#![allow(dead_code)]

use std::path::Path;

use hook_core::Check;
use hook_parity::{run_rust, Outcome, Side};
use regex::Regex;
use serde_json::{json, Value};

const STATE_FOLDERS: [&str; 2] = ["state", "holders"];

fn files(dir: &Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        // The launcher's own heartbeats, the service's work in the port; what a writer was told, kept by the port alone; and
        // the port's folder of half-written claim files.
        if ["gate-heartbeats", "block-once", "_writes"].iter().any(|own| entry.file_name() == *own) {
            continue;
        }
        if path.is_dir() {
            files(&path, found);
        } else {
            found.push((entry.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(&path).unwrap_or_default()));
        }
    }
}

fn seen(side: &Side, outcome: &Outcome) -> String {
    let folder = side.dir.rsplit(['/', '\\']).next().unwrap();
    let mut left = Vec::new();
    for state in STATE_FOLDERS {
        files(Path::new(&format!("{}/{state}", side.dir)), &mut left);
    }
    let hashed = Regex::new("[0-9a-f]{8,}").unwrap();
    let mut left: Vec<String> = left.iter().map(|(name, text)| format!("{}: {text}", hashed.replace_all(name, "H"))).collect();
    left.sort();
    let text = format!("{}\n{}\n{}\n{}", outcome.status, outcome.stdout, outcome.stderr, left.concat()).replace(folder, "FIXTURE");
    let times = Regex::new(r"\b1[0-9]{12}\b|[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:.]+Z").unwrap();
    times.replace_all(&text, "TIME").replace("\\\\", "/").replace('\\', "/")
}

/// What the JavaScript ended the last event with, and how the port differs: the first such line, then both whole.
pub struct Compared {
    pub javascript: Outcome,
    pub differs: Option<String>,
    /// The JavaScript side's answer and the state files it left, so a case can show there was something to compare.
    pub wrote: String,
}

/// `events` are the fields of each payload, run in order; `seed` prepares each fixture alike.
pub fn both(check: &dyn Check, seed: impl Fn(&Side), events: &[&dyn Fn(&Side) -> Value]) -> Compared {
    let script = format!("{}.mjs", check.name());
    let run = |way: &str, javascript: bool| {
        let side = Side::new(way);
        seed(&side);
        let mut last = Outcome::default();
        for event in events {
            let mut payload = json!({ "session_id": "parity", "cwd": side.repo });
            payload.as_object_mut().unwrap().extend(event(&side).as_object().unwrap().clone());
            last = if javascript { side.run_js(&script, &payload) } else { run_rust(check, &payload, &side) };
        }
        let text = seen(&side, &last);
        (last, text)
    };
    let (javascript, a) = run("js", true);
    let (_, b) = run("rs", false);
    let differs = (a != b).then(|| {
        let line = a.lines().zip(b.lines()).find(|(x, y)| x != y).map_or_else(|| "one says more".to_string(), |(x, y)| format!("JavaScript: {x}\nRust:       {y}"));
        format!("{line}\n=== JavaScript (status, stdout, stderr, files left)\n{a}\n=== Rust\n{b}")
    });
    Compared { javascript, differs, wrote: a }
}

/// The fields of a tool event on the file `relative` of the fixture's repo.
pub fn on_file(side: &Side, event: &str, tool: &str, relative: &str, input: Value) -> Value {
    let mut input = input;
    input["file_path"] = Value::from(format!("{}/{relative}", side.repo));
    json!({ "hook_event_name": event, "tool_name": tool, "tool_input": input })
}
