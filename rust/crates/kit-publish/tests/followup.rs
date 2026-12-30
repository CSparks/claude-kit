//! The run of the test files a publish owes, on an export beside the checkout.

mod place;

use std::fs;

use place::{names, Place};
use serde_json::{json, Value};

/// The suite of the export: it names its git facts, and what it is told failed.
const SUITE: &str = r"
const { execFileSync } = require('node:child_process');
const { existsSync, readFileSync, writeFileSync } = require('node:fs');
const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim();
const files = JSON.parse(readFileSync(process.env.KIT_TEST_FILES, 'utf8'));
const seen = { files, dir: process.cwd(), status: git('status', '--porcelain'), commits: git('rev-list', '--count', 'HEAD'), subject: git('log', '-1', '--format=%s'), dirty: existsSync('dirty.txt'), times: process.env.KIT_TEST_TIMES };
writeFileSync(process.env.SEEN, JSON.stringify(seen));
if (process.env.RED) { if (process.env.RED !== 'silent') writeFileSync(process.env.KIT_TEST_FAILED_FILE, JSON.stringify([process.env.RED])); process.exit(1); }
";

fn record(place: &Place) -> Value {
    serde_json::from_str(&fs::read_to_string(place.dir.path("runtime/publish-followup.json")).unwrap()).unwrap()
}

#[test]
fn owed_files_run_on_the_committed_tree_and_the_record_says_how_they_went() {
    let mut place = Place::new("publish-owed");
    place.write("package.json", r#"{ "scripts": { "test": "node suite.cjs" } }"#);
    place.write("suite.cjs", SUITE);
    let sha = place.commit();
    place.write("dirty.txt", "x");
    let seen = place.dir.path("seen.json");
    place.env.set("SEEN", &seen);
    assert_eq!(place.call_as(None, &["--followup"]).stderr, "runtime-publish: no publish follow-up is recorded\n");
    place.dir.write("runtime/publish-followup.json", &json!({ "sha": "abc1234", "files": ["a.test", "b.test"], "state": "pending", "failed": [], "pid": 1, "startedAt": "then", "finishedAt": null }).to_string());
    fs::create_dir_all(place.dir.path(".kit-verify-abc1234-2147483646/deep")).unwrap();

    place.env.set("RED", "b.test");
    let answer = place.call_as(None, &["--followup"]);
    assert_eq!((answer.code, answer.stdout.as_str()), (1, "follow-up FAILED: b.test\n"), "{}", answer.stderr);
    assert!(answer.stderr.starts_with("runtime-publish phases: sweep ") && answer.stderr.lines().count() == 1, "{}", answer.stderr);
    let saw: Value = serde_json::from_str(&fs::read_to_string(&seen).unwrap()).unwrap();
    assert_eq!(saw["files"], json!(["a.test", "b.test"]));
    assert_eq!([&saw["status"], &saw["commits"], &saw["subject"], &saw["dirty"]], [&json!(""), &json!("1"), &json!(format!("export of {sha}")), &json!(false)]);
    assert!(saw["times"].as_str().is_some_and(|times| times.starts_with(&place.repo().replace('/', std::path::MAIN_SEPARATOR_STR))), "{saw}");
    assert!(!names(&place.dir.path("")).iter().any(|name| name.starts_with(".kit-verify-")), "the export goes, and what a dead run left");
    let held = record(&place);
    assert_eq!([&held["state"], &held["failed"], &held["sha"], &held["pid"]], [&json!("failed"), &json!(["b.test"]), &json!("abc1234"), &json!(std::process::id())]);
    assert_eq!(held.as_object().unwrap().keys().collect::<Vec<_>>(), ["sha", "files", "state", "failed", "pid", "startedAt", "finishedAt"]);

    place.env.set("RED", "silent");
    let answer = place.call_as(None, &["--followup", "HEAD"]);
    assert!(answer.code == 1 && answer.stderr.ends_with("the follow-up run exited 1 without naming a failed file\n"), "{answer:?}");
    assert_eq!(record(&place)["state"], "failed", "a run that says nothing changes nothing");

    place.env.remove("RED");
    let answer = place.call_as(None, &["--followup", &sha]);
    assert_eq!((answer.code, answer.stdout.as_str()), (0, "follow-up passed: 1 file(s)\n"), "only what failed runs again: {}", answer.stderr);
    assert_eq!((&record(&place)["state"], &record(&place)["failed"]), (&json!("passed"), &json!([])));
}
