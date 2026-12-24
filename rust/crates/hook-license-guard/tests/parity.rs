//! hooks/license-guard.mjs and the check on the same payloads, both fed the same registry answers: no lookup leaves
//! the machine.

use hook_core::{Call, Check, Verdict};
use hook_license_guard::{judge, Registry, Reply};
use hook_parity::differences::listed;
use hook_parity::{tool_call, Pair, Report, Side};
use serde_json::{json, Map, Value};

const NPM: [(&str, &str); 8] = [
    ("closed-pkg", "\"UNLICENSED\""),
    ("lodash", "\"MIT\"\n"),
    ("gpl-pkg", "\"GPL-3.0\"\n"),
    ("bare-pkg", ""),
    ("see-pkg", "\"SEE LICENSE IN x\""),
    ("old-pkg", "{\"type\":\"MIT\"}"),
    ("two-pkg", "[\"EUPL\",null]"),
    ("both-pkg", "\"MIT AND GPL-3.0\""),
];
const CRATES: [(&str, &str); 4] = [
    // A name that is code to the JavaScript: here it is only a name, and the registry calls it permissive.
    ("x'*process.stdout.write('GPL')*process.exit()*'", "{\"versions\":[{\"num\":\"1.0.0\",\"license\":\"MIT\"}]}"),
    // The license stands where each side reads it: the JavaScript on the crate, the port on the version.
    ("serde", "{\"crate\":{\"license\":\"MIT OR Apache-2.0\"},\"versions\":[{\"num\":\"1.0.0\",\"license\":\"MIT OR Apache-2.0\"}]}"),
    ("copyleft", "{\"crate\":{\"license\":\" AGPL-3.0 \"},\"versions\":[{\"num\":\"1.0.0\",\"license\":\" AGPL-3.0 \"}]}"),
    ("unnamed", "{\"crate\":{\"license\":null},\"versions\":[{\"num\":\"1.0.0\",\"license\":null}]}"),
];
const LISTED: usize = 5;

struct Table;

fn reply(table: &[(&str, &str)], pkg: &str) -> Reply {
    table.iter().find(|row| row.0 == pkg).map_or(Reply::Failed, |row| Reply::Text(row.1.to_string()))
}

impl Registry for Table {
    fn npm_view(&self, _: &Call, pkg: &str) -> Reply {
        reply(&NPM, pkg)
    }

    fn crate_record(&self, _: &Call, pkg: &str) -> Reply {
        reply(&CRATES, pkg)
    }
}

struct Stubbed;

impl Check for Stubbed {
    fn name(&self) -> &'static str {
        "license-guard"
    }

    fn check_id(&self) -> &'static str {
        "license"
    }

    fn run(&self, call: &Call) -> Verdict {
        judge(call, &Table)
    }
}

fn rows(table: &[(&str, &str)]) -> Map<String, Value> {
    table.iter().map(|row| (row.0.to_string(), json!(row.1))).collect()
}

/// Gives a side's JavaScript hook the table in place of the registries.
fn stub(side: &mut Side) {
    let preload = format!("{}/tests/stub.cjs", env!("CARGO_MANIFEST_DIR")).replace('\\', "/");
    side.env.set("LICENSE_STUB", &json!({ "npm": rows(&NPM), "crates": rows(&CRATES) }).to_string());
    side.env.set("NODE_OPTIONS", &format!("--require \"{preload}\""));
}

/// One case in a fresh pair of fixtures, `fields` being the event's own.
fn run(adopt: bool, fields: &Value, extra: &[(&str, &str)]) -> Report {
    let mut pair = Pair::new(|side| {
        if adopt {
            side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        } else {
            std::fs::remove_dir_all(format!("{}/.ai", side.repo)).expect("unadopt");
        }
    });
    for side in &mut pair.sides {
        stub(side);
        for (name, value) in extra {
            side.env.set(name, value);
        }
    }
    pair.compare(&Stubbed, |side| {
        let mut payload = json!({ "session_id": "parity", "cwd": side.repo });
        payload.as_object_mut().expect("an object").extend(fields.as_object().expect("an object").clone());
        payload
    })
}

fn bash(command: &str) -> Value {
    tool_call("Bash", json!({ "command": command }))
}

fn agrees(adopt: bool, fields: &Value, extra: &[(&str, &str)], status: i32) {
    let report = run(adopt, fields, extra);
    report.assert_passes();
    assert_eq!(report.first_difference, None, "{fields}");
    assert_eq!(report.javascript.status, status, "{fields}: {report:?}");
}

#[test]
fn crate_refusals_and_passes_are_the_same() {
    for (command, status) in [
        ("cargo add copyleft", 2),
        ("cargo add serde copyleft unnamed gone@1.0 --features x", 2),
        ("cargo add serde", 0),
    ] {
        agrees(true, &bash(command), &[], status);
    }
}

#[test]
fn npm_refusals_are_the_same() {
    agrees(true, &bash("npm install gpl-pkg bare-pkg see-pkg old-pkg two-pkg lodash && yarn add gone"), &[], 2);
}

#[test]
fn commands_that_add_nothing_are_the_same() {
    for command in [
        "npm run build",
        "git commit -m foo",
        "",
        "npm install some-gpl-package [allow-license: devtools only, never ships]",
        "npm install --save-dev",
        "npm install ./my-local-pkg",
    ] {
        agrees(true, &bash(command), &[], 0);
    }
}

#[test]
fn a_missing_field_another_tool_an_unadopted_repo_and_the_escape_are_the_same() {
    agrees(true, &tool_call("Bash", json!({})), &[], 0);
    agrees(true, &json!({ "hook_event_name": "PreToolUse" }), &[], 0);
    agrees(true, &tool_call("PowerShell", json!({ "command": "cargo add copyleft" })), &[], 2);
    agrees(true, &tool_call("Write", json!({ "file_path": "a", "content": "cargo add copyleft" })), &[], 0);
    agrees(false, &bash("cargo add copyleft"), &[], 0);
    agrees(true, &bash("cargo add copyleft"), &[("CLAUDE_KIT_ALLOW_LICENSE", "1")], 0);
}

#[test]
fn every_listed_difference_holds() {
    let entries: Vec<_> = listed().into_iter().filter(|entry| entry.check == "license-guard").collect();
    assert_eq!(entries.len(), LISTED);
    for entry in entries {
        run(true, &entry.input, &[]).assert_passes();
    }
}

/// The unstubbed JavaScript cannot start `npm.cmd` by the name `npm`, so it passes without reaching a registry. Only
/// Windows, so this difference is measured here and is no entry of `differences.json`.
#[cfg(windows)]
#[test]
fn the_javascript_starts_no_npm_on_windows() {
    let side = Side::new("js");
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "parity", "cwd": side.repo, "tool_name": "Bash", "tool_input": { "command": "npm install gpl-pkg" } });
    let outcome = side.run_js("license-guard.mjs", &payload);
    assert_eq!(outcome.status, 0, "{outcome:?}");
    assert!(outcome.stderr.contains("license OK"), "{outcome:?}");
}
