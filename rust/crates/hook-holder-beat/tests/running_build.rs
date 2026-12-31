//! No edit lands in a file a running build compiles, whoever makes it and whoever started the build (KIT-D240), and an edit
//! let in beside a build of its crate says why in the log.

mod game;

use std::thread;

use game::{Crate, HELD, LONG_MS, SESSION};
use hook_core::testing::TEST_NOW_MS;
use hook_file_rules::broken_crates::Markers;
use hook_holder_beat::CHECK;
use kit_base::paths::git_root_of_file;
use kit_broker::slots::write_window::{kind, open_window, Place};
use kit_shell::judges::shell_snapshot::content_hash_of;
use serde_json::json;
use tree_changes::turns_of;

#[test]
fn an_edit_after_a_landed_one_of_the_same_crate_waits_for_the_build() {
    let game = Crate::new("running-landed");
    let call = game.call(SESSION, "a", "src/f0.rs", LONG_MS);
    let tree = git_root_of_file(&game.temp.path("repo/src/f0.rs"), &call.env);
    let landed = json!({ "p": "src/f7.rs", "h": content_hash_of(&tree, "src/f7.rs"), "ts": TEST_NOW_MS - 6_000, "w": "s|a" });
    turns_of(&call).append_record(&tree, "toolwrites", &landed);
    game.build_starts();
    game.waits_for_the_build("a", "src/f0.rs");
}

#[test]
fn a_writer_repairing_its_own_break_waits_for_a_running_build() {
    let game = Crate::new("running-repair");
    let markers = Markers::of(&game.call(SESSION, "a", "src/f0.rs", LONG_MS).env);
    let at = "2026-01-02T03:03:00.000Z";
    std::fs::create_dir_all(&markers.dir).unwrap();
    std::fs::write(format!("{}/one.json", markers.dir), json!({ "crate": game.temp.path("repo"), "writer": "s|a", "since": at, "checkedAt": at }).to_string()).unwrap();
    game.build_starts();
    game.waits_for_the_build("a", "src/f0.rs");
}

#[test]
fn a_sessions_own_edit_waits_for_its_own_build() {
    let game = Crate::new("running-own");
    for (agent, builder, file) in [("a", "s|a", "src/f0.rs"), ("a", "s|", "src/f1.rs"), ("", "s|", "src/f2.rs"), ("", "s|a", "src/f3.rs")] {
        game.build_with(&[("writer", builder)]);
        game.waits_for_the_build(agent, file);
    }
}

#[test]
fn a_refusal_never_calls_the_writers_own_build_anothers() {
    let game = Crate::new("running-text");
    game.build_with(&[("writer", "s|a")]);
    let text = game.edit("a", "src/f0.rs", 0).refusal.expect("held past the cap");
    assert!(text.starts_with("BLOCKED: a cargo build still compiles src/f0.rs"), "{text}");
    let text = game.edit("a", "src/f1.rs", 0).refusal.expect("half a batch");
    assert!(text.contains("KIT-T1281") && text.contains("because a cargo build was compiling it"), "{text}");
    assert!(text.contains("Send that edit again first, word for word: it waits for the build by itself"), "{text}");
    assert!(!text.contains("builds --wait"), "{text}");
}

#[test]
fn a_refused_edit_says_to_send_it_unchanged_and_a_changed_one_is_refused_until_it_lands() {
    let game = Crate::new("running-changed");
    let sent = |text: &str| {
        let mut call = game.call(SESSION, "a", "src/f0.rs", 0);
        let mut payload = call.payload.value().clone();
        payload["tool_input"]["old_string"] = json!("one");
        payload["tool_input"]["new_string"] = json!(text);
        call.payload = hook_core::Payload::from_value(payload).expect("a payload");
        CHECK.run(&call).unwrap().refusal
    };
    game.build_starts();
    let first = sent("two").expect("held past the cap");
    assert!(first.contains("Send the edit again word for word.") && first.contains("a changed version is refused"), "{first}");
    game.build_ends();
    let changed = sent("three").expect("the first one is not sent again yet");
    assert!(changed.contains("word for word") && changed.contains("A changed\nversion of it is refused like the rest"), "{changed}");
    assert_eq!(sent("two"), None, "sent again unchanged");
    assert_eq!(sent("three"), None, "the new version after it");
}

#[test]
fn a_members_own_edit_waits_for_its_round() {
    let game = Crate::new("running-member");
    game.build_with(&[("writer", "s|a")]);
    game.round_starts();
    thread::scope(|scope| {
        let waiting = scope.spawn(|| game.edit("a", "src/f0.rs", LONG_MS));
        game.until_waiting(1);
        game.build_ends();
        thread::sleep(HELD);
        assert!(!waiting.is_finished(), "the round still compiles the file");
        game.round_ends();
        assert_eq!(waiting.join().unwrap().refusal, None);
    });
    assert_eq!(game.lines().pop().unwrap()["build"]["writer"], json!("round|r1"));
}

#[test]
fn a_writers_own_queued_build_takes_the_file_before_its_edit_lands() {
    let game = Crate::new("running-own-queue");
    game.build_starts();
    game.queue_build("s|a");
    thread::scope(|scope| {
        let waiting = scope.spawn(|| game.edit("a", "src/f0.rs", LONG_MS));
        game.until_waiting(1);
        game.build_ends();
        thread::sleep(HELD);
        let entered = waiting.is_finished();
        game.unqueue_build();
        assert!(!entered, "the queued build is due to take the file");
        assert_eq!(waiting.join().unwrap().refusal, None);
    });
}

#[test]
fn a_queued_build_that_stands_aside_does_not_delay_the_edit() {
    let game = Crate::new("running-yields");
    game.build_starts();
    game.queue_yielding_build("s|a");
    // `waits_for_the_build` asserts the edit holds for the running build and lands once it ends, the ticket still queued.
    let begun = std::time::Instant::now();
    game.waits_for_the_build("a", "src/f0.rs");
    assert!(begun.elapsed() < std::time::Duration::from_secs(4), "it waited out the handover to a build that is not ahead: {:?}", begun.elapsed());
}

#[test]
fn a_hand_hold_still_lets_its_writer_edit() {
    let game = Crate::new("running-hand");
    let call = game.call(SESSION, "a", "src/f0.rs", LONG_MS);
    let (repo, file) = (game.temp.path("repo"), game.temp.path("repo/src/f0.rs"));
    // What `builds --wait` leaves for the writer it told the file is free, and a build lane paused for hand edits.
    open_window(&file, "s|a", 90, kind::FREE, TEST_NOW_MS, Place { cwd: &repo, env: &call.env }).unwrap();
    game.temp.write("repo/target/broker/dirty-hold.json", &json!({ "id": "j", "repo": "repo", "touched": ["src/f0.rs"], "since": "2026-01-02T03:04:00.000Z" }).to_string());
    assert_eq!(CHECK.run(&call).unwrap().refusal, None);
    assert!(game.lines().is_empty(), "neither is a build that compiles");
}

#[test]
fn two_waiting_edits_of_one_batch_both_land_when_the_build_ends() {
    let game = Crate::new("running-batch");
    game.build_with(&[("writer", "s|a")]);
    thread::scope(|scope| {
        let edits = ["src/f0.rs", "src/f1.rs"].map(|file| {
            let game = &game;
            scope.spawn(move || game.edit("a", file, LONG_MS))
        });
        thread::sleep(HELD);
        let entered = edits.iter().any(|edit| edit.is_finished());
        game.build_ends();
        assert!(!entered, "an edit landed in the running build");
        for edit in edits {
            assert_eq!(edit.join().unwrap().refusal, None);
        }
    });
    assert_eq!(game.lines().iter().filter(|line| line["outcome"] == "landed").count(), 2);
}

#[test]
fn an_edit_let_in_beside_a_build_of_its_crate_leaves_one_line_with_the_reason() {
    let game = Crate::new("running-beside");
    game.temp.write("repo/src/loose.rs", "x();\n");
    game.temp.write("repo/.claude-kit-ignore.yaml", "checkout-holder:\n  - \"**/f1.rs\"\n");
    let cases = [
        ("running", "src/f0.rs", "landed: the build is past its compile phase"),
        ("compiling", "src/loose.rs", "landed: no module reaches the file"),
        ("compiling", "src/f1.rs", "landed: the project excludes the file from this check"),
    ];
    for (n, (phase, file, reason)) in cases.into_iter().enumerate() {
        game.build_with(&[("phase", phase)]);
        assert_eq!(game.edit("a", file, 0).refusal, None, "{file}");
        let lines = game.lines();
        assert_eq!(lines.len(), n + 1, "{file}");
        let line = &lines[n];
        assert_eq!((&line["event"], &line["outcome"], &line["build"]["writer"], &line["waited_ms"]), (&json!("end"), &json!(reason), &json!("o|x"), &json!(0)));
    }
    assert_eq!(game.edit("a", "README.md", 0).refusal, None);
    assert_eq!(game.lines().len(), cases.len(), "a file no build reads leaves no line");
}
