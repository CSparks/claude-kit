//! The cases of hooks/build-tree.test.mjs, and the lines against the JavaScript's over one fixture sweep folder.

use std::path::Path;
use std::process::Command;

use kit_base::jspath;
use kit_base::Env;
use serde_json::json;

use super::*;
use crate::builds::drives::drive_of;
use crate::builds::receipt::{gb, GIB};
use crate::scratch::Scratch;
use crate::slots::iso_time::iso_string;

fn javascript(env: &[(&str, &str)]) -> Vec<String> {
    let module = jspath::slashed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../hooks/legacy/lib/build-tree.mjs").to_string_lossy());
    let script = "const [, url] = process.argv.slice(1); const { pathToFileURL } = await import('node:url'); \
        const { buildStorageLines } = await import(pathToFileURL(url)); console.log(JSON.stringify(buildStorageLines()));";
    let done = Command::new("node").args(["--input-type=module", "-e", script, "list", &module]).envs(env.iter().copied()).output().expect("node");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    serde_json::from_slice(&done.stdout).expect("json")
}

/// The free space of a live drive moves between the two sides.
fn without_free(lines: &[String]) -> Vec<String> {
    lines.iter().map(|l| l.split_once(" GB free of ").map_or_else(|| l.clone(), |(_, rest)| rest.to_string())).collect()
}

#[test]
fn a_tie_rounds_up_as_to_fixed_does() {
    assert_eq!([gb(0.25 * GIB), gb(0.75 * GIB), gb(GIB), gb(1.05 * GIB)], ["0.3", "0.8", "1.0", "1.1"]);
}

#[test]
fn the_size_of_a_profile_folder_that_was_emptied_no_longer_counts() {
    let scratch = Scratch::new("storage-emptied");
    let (home, full, emptied) = (scratch.path("sweep"), scratch.path("full/debug"), scratch.path("emptied/debug"));
    scratch.write("full/debug/deps/a.rlib", "a");
    std::fs::create_dir_all(&emptied).expect("profile");
    for (name, profile) in [("a", &full), ("b", &emptied)] {
        scratch.write(&format!("sweep/claude-kit-build-storage/measure-{name}.json"), &json!({ "profile": profile, "total": GIB }).to_string());
    }
    let env = Env::from_pairs([("CLAUDE_KIT_SWEEP_HOME", home.as_str())]);
    let counted: Vec<_> = crate::builds::ledger::all_measures(&env).iter().map(|record| record["profile"].clone()).collect();
    assert_eq!(counted, [json!(full)]);
}

#[test]
fn the_lines_are_the_javascripts_near_a_limit_and_quiet_within_it() {
    let scratch = Scratch::new("storage");
    let home = scratch.path("sweep");
    let profile = scratch.path("project/target/debug");
    scratch.write("project/target/debug/deps/a.rlib", "a");
    let now = kit_base::clock::Clock::system().now_ms;
    let drive = drive_of(&scratch.root(), &profile).expect("drive").id;
    scratch.write("sweep/claude-kit-build-storage.json", r#"{"capGb":1,"floorGb":0.000001}"#);
    scratch.write("sweep/claude-kit-build-storage/measure-a.json", &json!({ "profile": profile, "project": "small", "total": 0.25 * GIB }).to_string());
    scratch.write("sweep/claude-kit-build-storage/measure-b.json", &json!({ "profile": profile, "project": "big", "total": 2.0 * GIB }).to_string());
    scratch.write("sweep/claude-kit-build-storage/measure-c.json", &json!({ "profile": scratch.path("gone"), "project": "x", "total": 1 }).to_string());
    let unverified = json!([{ "drive": drive, "dir": "D", "bytes": 11.0 * GIB }, { "drive": "Q:", "dir": "E", "bytes": 11.0 * GIB }]);
    scratch.write("sweep/build-sweep.log", &format!("{}\n", json!({ "at": iso_string(now - 5 * 86_400_000), "unverifiedDirs": unverified })));
    let env = Env::from_pairs([("CLAUDE_KIT_SWEEP_HOME", home.as_str()), ("CLAUDE_KIT_SWEEP_SCHEDULED", "1")]);
    let ours = build_storage_lines(now, &scratch.root(), &env);
    let theirs = javascript(&[("CLAUDE_KIT_SWEEP_HOME", home.as_str()), ("CLAUDE_KIT_SWEEP_SCHEDULED", "1")]);
    assert_eq!(ours.len(), 4, "{ours:?}");
    // The old lines name the old command.
    let theirs: Vec<String> = theirs.iter().map(|line| line.replace("node <kit>/scripts/build-sweep.mjs", crate::builds::status::COMMAND)).collect();
    assert_eq!(without_free(&ours), without_free(&theirs));
    scratch.write("sweep/claude-kit-build-storage.json", r#"{"mode":"enforce","capGb":100000,"floorGb":0.000001}"#);
    scratch.write("sweep/build-sweep.log", &format!("{}\n", json!({ "at": iso_string(now) })));
    assert!(build_storage_lines(now, &scratch.root(), &env).is_empty());
}
