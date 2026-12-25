//! The port against the JavaScript on a registered framework checkout: uncommitted work the session wrote, a commit not
//! on origin/main, landed work, and a session that wrote nothing there. Then the cost of an ordinary stop.

use hook_core::testing::{TempDir, TestCall};
use hook_framework_drift_stop::CHECK;
use hook_parity::{compare, Report, Side};
use serde_json::{json, Value};

fn git(side: &Side, args: &[&str]) {
    let mut all = vec!["-C", "../dev/rapid-game", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    all.extend_from_slice(args);
    side.git(&all);
}

fn path(side: &Side, below: &str) -> String {
    format!("{}/{below}", side.dir.replace('\\', "/"))
}

fn framework(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("dev/rapid-game/src/a.rs", "fn a() {}\n");
    side.git(&["init", "-q", "-b", "main", "../dev/rapid-game"]);
    git(side, &["add", "."]);
    git(side, &["commit", "-q", "-m", "seed"]);
    git(side, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    side.write("registry.json", &json!({ "projects": { "rapid-game": path(side, "dev/rapid-game") }, "excluded": [] }).to_string());
}

fn entry(side: &Side, file: &str) -> String {
    format!("{}\n", json!({ "type": "assistant", "timestamp": "2026-06-15T09:00:00.000Z", "message": { "content": [{ "type": "tool_use", "name": "Edit", "input": { "file_path": path(side, file), "new_string": "fn a() { 2 }\n" } }] } }))
}

fn stop_after(change: impl Fn(&Side), written: &str) -> Report {
    compare(
        CHECK,
        |side| {
            framework(side);
            change(side);
            side.write("t.jsonl", &entry(side, written));
        },
        |side| -> Value { json!({ "hook_event_name": "Stop", "session_id": "parity", "cwd": side.repo, "transcript_path": path(side, "t.jsonl") }) },
    )
}

/// Outputs are compared before files; the once-only record of a block is kept elsewhere by the port.
fn agrees(report: &Report) {
    if let Err(why) = &report.verdict {
        assert!(why.contains("differs: state/block-once/") || why.contains("differs: cache/"), "{why}");
    }
}

#[test]
fn uncommitted_and_unpushed_framework_work_is_held_as_the_javascript_holds_it() {
    let dirty = stop_after(|side| side.write("dev/rapid-game/src/a.rs", "fn a() { 2 }\n"), "dev/rapid-game/src/a.rs");
    assert_eq!(dirty.javascript.status, 2, "{:?}", dirty.javascript);
    agrees(&dirty);
    let unpushed = stop_after(
        |side| {
            side.write("dev/rapid-game/src/a.rs", "fn a() { 3 }\n");
            git(side, &["commit", "-q", "-am", "work"]);
        },
        "dev/rapid-game/src/a.rs",
    );
    assert_eq!(unpushed.javascript.status, 2, "{:?}", unpushed.javascript);
    agrees(&unpushed);
}

#[test]
fn a_write_that_reached_the_framework_main_is_no_longer_the_sessions() {
    let landed = stop_after(
        |side| {
            side.write("dev/rapid-game/src/a.rs", "fn a() { 2 }\n");
            git(side, &["commit", "-q", "-am", "work"]);
            git(side, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
            side.write("dev/rapid-game/src/a.rs", "fn a() { 9 }\n");
        },
        "dev/rapid-game/src/a.rs",
    );
    assert_eq!(landed.javascript.status, 0, "{:?}", landed.javascript);
    agrees(&landed);
    assert_eq!(landed.rust.status, 0, "{:?}", landed.rust);
}

#[test]
fn a_session_that_wrote_no_framework_file_is_not_held() {
    let other = stop_after(|side| side.write("dev/rapid-game/src/a.rs", "fn a() { 2 }\n"), "repo/x.txt");
    assert_eq!(other.javascript.status, 0);
    agrees(&other);
}

#[test]
fn an_ordinary_stop_starts_nothing() {
    let repo = TempDir::new("drift-cost");
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    repo.write(".git/objects/info/packs", "");
    repo.write(".git/refs/heads/.keep", "");
    repo.write(".ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let line = json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "name": "Edit", "input": { "file_path": repo.path("src/a.rs"), "new_string": "x" } }] } });
    let transcript = repo.write("t.jsonl", &format!("{line}\n").repeat(2_000));
    let stop = json!({ "hook_event_name": "Stop", "session_id": "s", "transcript_path": transcript });
    let call = TestCall::new(stop).cwd(&repo.path("")).kit_root(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."));
    call.assert_within(CHECK, CHECK.budget()).expect("an ordinary stop");
}
