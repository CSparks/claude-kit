//! What the publisher is told of a copy's hooks.json, case by case beside scripts/publish-wiring.mjs, which it still calls.

use std::fs;
use std::process::Command;

use hook_core::testing::TempDir;
use hook_service::published_wiring::faults;
use serde_json::{json, Value};

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const CLIENT: &str = "${CLAUDE_PLUGIN_ROOT}/bin/kit-hook";
const RUN: &str = "node \"${CLAUDE_PLUGIN_ROOT}/hooks/compat-run.mjs\" gate.mjs --quick other.mjs";
const HELD: [&str; 8] = [
    "rust/Cargo.toml",
    "hooks/compat-run.mjs",
    "hooks/gate.mjs",
    "hooks/other.mjs",
    "hooks/service-module/module.js",
    "hooks/service-module/loaded.mjs",
    "bin/kit-hook.exe",
    "bin/hook-service",
];

fn read(path: &str) -> Value {
    serde_json::from_slice(&fs::read(format!("{KIT}/{path}")).unwrap()).unwrap()
}

/// What the script of the publisher says of `tree`, None when it is gone or this machine has no Node.
fn of_the_script(tree: &str) -> Option<Vec<String>> {
    let script = fs::canonicalize(format!("{KIT}/scripts/publish-wiring.mjs")).ok()?.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    let run = "const { wiringFaults } = await import(require('node:url').pathToFileURL(process.argv[1]).href); console.log(JSON.stringify(wiringFaults(process.argv[2])));";
    let said = Command::new("node").args(["-e", &format!("(async () => {{ {run} }})()"), &script, tree]).output().ok()?;
    assert!(said.status.success(), "{}", String::from_utf8_lossy(&said.stderr));
    Some(serde_json::from_slice(&said.stdout).unwrap())
}

/// A copy that holds [`HELD`] without what starts with `left`, wired so; what is told of it.
fn told(wiring: &Value, left: &str) -> Vec<String> {
    let copy = TempDir::new("wiring");
    for file in HELD.iter().filter(|file| left.is_empty() || !file.starts_with(left)) {
        copy.write(file, "\n");
    }
    copy.write("hooks/hooks.json", &wiring.to_string());
    let found = faults(&copy.path(""));
    if let Some(theirs) = of_the_script(&copy.path("")) {
        assert_eq!(found, theirs, "{wiring}");
    }
    found
}

fn by_program(on_failure: Value) -> Value {
    json!({ "hooks": {
        "SessionStart": [{ "hooks": [{ "command": RUN }, { "command": "\"${CLAUDE_PLUGIN_ROOT}/bin/hook-service\" --start" }] }],
        "PreToolUse": [{ "hooks": [{ "command": CLIENT, "args": ["claude", "PreToolUse"], "onFailure": on_failure }] }],
    } })
}

const UNJUDGED: &str = "refuses the call when it fails";

#[test]
fn the_wiring_of_every_session_today_is_published_and_a_copy_without_its_files_is_not() {
    let live = read("hooks/hooks.json");
    assert_eq!(told(&live, ""), [""; 0]);
    assert_eq!(told(&live, "hooks/service-module/module.js"), ["hooks/hooks.json names hooks/service-module/module.js, which the copy does not hold"]);
    assert_eq!(told(&live, "hooks/service-module/loaded.mjs"), ["hooks/hooks.json names hooks/service-module/loaded.mjs, which the copy does not hold"]);
    let mut without = live;
    without["modules"] = json!([]);
    assert!(told(&without, "")[0].contains(UNJUDGED));
}

#[test]
fn the_wiring_of_the_door_is_published_and_one_that_lets_a_call_pass_is_not() {
    for file in ["claude-http.json", "claude.json"] {
        let wiring = read(&format!("rust/crates/hook-service/wiring/{file}"));
        assert_eq!(told(&wiring, ""), [""; 0], "{file}");
        assert_eq!(told(&wiring, "bin/kit-hook"), ["hooks/hooks.json names bin/kit-hook, which the copy does not hold"], "{file}, named by many lines and told once");
        let mut passes = wiring;
        passes["hooks"]["PreToolUse"][0]["hooks"][0].as_object_mut().unwrap().remove("onFailure");
        assert!(matches!(&told(&passes, "")[..], [only] if only.contains(UNJUDGED)), "{file}");
    }
}

#[test]
fn a_line_for_each_event_is_judged_by_what_it_runs() {
    assert_eq!(told(&by_program("block".into()), ""), [""; 0]);
    assert!(told(&by_program(Value::Null), "")[0].contains(UNJUDGED));
    assert_eq!(told(&by_program("block".into()), "hooks/other.mjs"), ["hooks/hooks.json names hooks/other.mjs, which the copy does not hold"]);
    assert_eq!(told(&by_program(Value::Null), "bin/hook-service").len(), 2, "every fault is told");
    let elsewhere = json!({ "hooks": { "PreToolUse": [{ "hooks": [{ "type": "http", "url": "http://10.0.0.1:28457/claude/PreToolUse", "onFailure": "block" }] }] } });
    assert!(told(&elsewhere, "")[0].contains(UNJUDGED));
    assert!(told(&json!({}), "")[0].contains(UNJUDGED));
}

#[test]
fn a_tree_without_programs_or_wiring_has_no_fault_and_a_damaged_wiring_has_one() {
    let copy = TempDir::new("wiring");
    copy.write("hooks/hooks.json", "{ no json");
    assert_eq!(faults(&copy.path("")), [""; 0], "no Rust workspace");
    copy.write("rust/Cargo.toml", "\n");
    // The reason is in the words of the reader, so it is the one text that differs from the script's.
    for found in [Some(faults(&copy.path(""))), of_the_script(&copy.path(""))].into_iter().flatten() {
        assert!(matches!(&found[..], [only] if only.starts_with("hooks/hooks.json cannot be read (")), "{found:?}");
    }
}

#[test]
fn the_program_prints_each_fault_and_ends_with_a_failure() {
    let copy = TempDir::new("wiring");
    let asked = || Command::new(env!("CARGO_BIN_EXE_hook-service")).args(["--wiring", &copy.path("")]).output().unwrap();
    assert!(asked().status.success() && asked().stdout.is_empty());
    copy.write("rust/Cargo.toml", "\n");
    copy.write("hooks/hooks.json", &json!({ "modules": ["./service-module/module.js"] }).to_string());
    assert!(!asked().status.success());
    assert_eq!(String::from_utf8_lossy(&asked().stdout), "hooks/hooks.json names hooks/service-module/module.js, which the copy does not hold\n");
}
