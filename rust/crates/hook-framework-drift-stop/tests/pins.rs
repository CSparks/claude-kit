//! A stop is held for a submodule pin this session moved and left uncommitted (KIT-T2373). The port alone.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Budget;
use hook_framework_drift_stop::CHECK;
use kit_base::Env;
use kit_store::frameworks::turn_writes::record_submodule_activity;
use serde_json::json;
use tree_changes::turns_of;

fn git(dir: &str, args: &[&str]) {
    let mut all = vec!["-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "protocol.file.allow=always"];
    all.extend_from_slice(args);
    let done = std::process::Command::new("git").args(all).output().unwrap();
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

/// A project `game` holding the submodule `rapid-game`, both committed.
fn world(temp: &TempDir) -> (String, String) {
    for repo in ["framework", "game"] {
        temp.write(&format!("{repo}/a.rs"), "fn a() {}\n");
        let dir = temp.path(repo);
        git(&dir, &["init", "-q", "-b", "main"]);
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-q", "-m", "seed"]);
    }
    temp.write("game/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    temp.write("t.jsonl", "");
    let game = temp.path("game");
    git(&game, &["submodule", "add", "-q", &temp.path("framework"), "rapid-game"]);
    git(&game, &["commit", "-q", "-am", "pin"]);
    let sub = format!("{game}/rapid-game");
    (game, sub)
}

fn stop(temp: &TempDir, game: &str, session: &str) -> TestCall {
    let payload = json!({ "hook_event_name": "Stop", "session_id": session, "cwd": game, "transcript_path": temp.path("t.jsonl") });
    let system = |name: &str| std::env::var(name).unwrap_or_default();
    TestCall::new(payload)
        .cwd(game)
        .env("PATH", &system("PATH"))
        .env("HOME", &temp.path("home"))
        .env("USERPROFILE", &temp.path("home"))
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
}

fn touched(temp: &TempDir, game: &str, sub: &str, session: &str) {
    let call = stop(temp, game, session).build();
    record_submodule_activity(&turns_of(&call), sub, session, &Env::from_process());
}

#[test]
fn a_moved_pin_holds_the_session_that_moved_it_once_until_it_is_committed() {
    let temp = TempDir::new("drift-pins");
    std::fs::create_dir_all(temp.path("home")).unwrap();
    let (game, sub) = world(&temp);
    touched(&temp, &game, &sub, "mover");

    let clean = stop(&temp, &game, "mover").run(CHECK).unwrap();
    assert!(!clean.is_refusal(), "{clean:?}");

    temp.write("game/rapid-game/a.rs", "fn a() { 2 }\n");
    git(&sub, &["commit", "-q", "-am", "work"]);
    let other = stop(&temp, &game, "bystander").assert_within(CHECK, Budget::ORDINARY).unwrap();
    assert!(!other.is_refusal(), "a session that did not move it: {other:?}");

    let held = stop(&temp, &game, "mover").run(CHECK).unwrap();
    assert!(held.is_refusal() && format!("{held:?}").contains("rapid-game"), "{held:?}");
    let again = stop(&temp, &game, "mover").run(CHECK).unwrap();
    assert!(!again.is_refusal(), "held once per pin: {again:?}");

    git(&game, &["commit", "-q", "-am", "pin moved"]);
    touched(&temp, &game, &sub, "later");
    let committed = stop(&temp, &game, "later").run(CHECK).unwrap();
    assert!(!committed.is_refusal(), "{committed:?}");
}
