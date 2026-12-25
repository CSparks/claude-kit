//! A case is one call, what the JavaScript says about it and what it does not.

use hook_parity::Side;
use serde_json::{json, Value};

use super::{difference, pair, run};

/// A brief no brief check has a word against.
pub const CLEAN: &str = "[job: build] [difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m] [prior-work-checked: none] fix the lap counter.";

pub type Prepare = fn(&Side);

pub struct Case {
    name: &'static str,
    prepare: Prepare,
    /// `%REPO%` and `%DIR%` stand for the fixture's paths.
    input: Value,
    extra: Value,
    /// Refusals by check id, or words of a warning: the JavaScript says each.
    says: &'static [&'static str],
    not: &'static [&'static str],
}

pub fn call(prompt: &str) -> Value {
    json!({ "subagent_type": "general-purpose", "description": "[Opus 5.0] do it", "model": "opus", "prompt": prompt })
}

pub fn with(mut input: Value, field: &str, value: Value) -> Value {
    input[field] = value;
    input
}

pub fn case(name: &'static str, input: Value, says: &'static [&'static str], not: &'static [&'static str]) -> Case {
    Case { name, prepare: |_| {}, input, extra: json!({}), says, not }
}

impl Case {
    pub fn on(mut self, prepare: Prepare) -> Case {
        self.prepare = prepare;
        self
    }

    pub fn payload(mut self, extra: Value) -> Case {
        self.extra = extra;
        self
    }
}

fn placed(value: &Value, side: &Side) -> Value {
    let repo = side.repo.replace('\\', "/");
    let dir = side.dir.replace('\\', "/");
    serde_json::from_str(&value.to_string().replace("%REPO%", &repo).replace("%DIR%", &dir)).expect("still JSON")
}

pub fn check(cases: Vec<Case>) {
    let mut failures = Vec::new();
    for case in cases {
        let sides = pair(&case.prepare);
        let ran = run(&sides, &|side| placed(&case.input, side), &|side| placed(&case.extra, side));
        let text = format!("{}{}", ran.javascript.stdout, ran.javascript.stderr);
        // A bare word of lower case and dashes is a check id, named by its refusal's footer.
        let said = |marker: &str| {
            if marker.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
                text.contains(&format!("(id: {marker})"))
            } else {
                text.contains(marker)
            }
        };
        for marker in case.says {
            if !said(marker) {
                failures.push(format!("{}: the JavaScript does not say {marker}:\n{text}", case.name));
            }
        }
        for marker in case.not {
            if said(marker) {
                failures.push(format!("{}: the JavaScript says {marker}:\n{text}", case.name));
            }
        }
        if let Some(differs) = difference(&ran) {
            failures.push(format!("{}: {differs}", case.name));
        }
    }
    assert!(failures.is_empty(), "{} failure(s):\n{}", failures.len(), failures.join("\n\n"));
}
