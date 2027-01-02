//! An edit that a running build holds waits in the gate, lands when the build ends and is logged (KIT-T2506).

mod game;

use std::thread;
use std::time::{Duration, Instant};

use game::{pairs, Crate, HELD, LONG_MS, MARGIN_MS, SESSION, WAITERS};
use hook_core::runs::WHOLE_EVENT;
use hook_core::testing::TEST_NOW_MS;
use hook_core::{Answer, Call, Check, Runner, Verdict};
use hook_holder_beat::stopped::note_stopped;
use hook_holder_beat::CHECK;
use kit_base::paths::git_root_of_file;
use kit_store::checkout_holder::{holders_dir, Claim, Holders};
use serde_json::json;

/// How long after the first try the refused edit is sent again.
const RESEND_MS: i64 = 35_000;
/// Shorter than the time an edit leaves a build queued ahead of it to take the file.
const HANDED_OVER: Duration = Duration::from_secs(3);

#[test]
fn a_held_edit_waits_and_lands_when_the_build_goes_and_both_ends_are_logged() {
    let game = Crate::new("wait-lands");
    game.build_starts();
    let call = game.call(SESSION, "a", "src/f0.rs", LONG_MS);
    let answer = thread::scope(|scope| {
        let waiting = scope.spawn(|| CHECK.run(&call).unwrap());
        game.until_waiting(1);
        thread::sleep(HELD);
        assert!(!waiting.is_finished(), "the build still compiles the file");
        assert_eq!(game.windows_of("src/f0.rs").len(), 1, "the waiting edit is under way");
        game.build_ends();
        waiting.join().unwrap()
    });
    assert_eq!((answer.refusal, answer.faults), (None, Vec::new()));
    assert_eq!(game.story("a"), pairs(&[("start", ""), ("end", "landed")]));
    let lines = game.lines();
    let (start, end) = (&lines[0], &lines[1]);
    let waited = end["waited_ms"].as_u64().unwrap();
    assert!((HELD.as_millis() as u64..LONG_MS).contains(&waited), "{waited}");
    assert_eq!(start["id"], end["id"]);
    assert_eq!((&end["kind"], &end["project"], &end["session"], &end["file"], &end["kit"]), (&json!("edit"), &json!("repo"), &json!(SESSION), &json!("src/f0.rs"), &json!("abc1234")));
    assert_eq!((&end["build"]["pid"], &end["build"]["writer"], &end["build"]["by"], &end["build"]["started"]), (&json!(std::process::id()), &json!("o|x"), &json!("the other agent"), &json!("2026-01-02T03:04:00.000Z")));
    assert!(end["build"]["command"].as_str().unwrap().ends_with("cargo test -p game"));
    assert!(end["start"].as_str() < end["end"].as_str());
    assert_eq!(call.env.starts() + call.env.shared_starts(), 0, "no program is started");
    assert!(u64::from(CHECK.waited_ms(&call)) >= waited, "the wait is told apart from the run");
    assert!(game.edit("b", "src/f0.rs", LONG_MS).refusal.expect("claimed").contains("KIT-T1114"));
}

#[test]
fn a_build_that_outlasts_the_wait_refuses_the_edit_in_three_lines_and_is_logged() {
    let game = Crate::new("wait-cap");
    game.build_starts();
    let started = Instant::now();
    let text = game.edit("a", "src/f0.rs", HELD.as_millis() as u64).refusal.expect("held past the cap");
    assert!(started.elapsed() >= HELD);
    assert_eq!(text.lines().count(), 3, "{text}");
    for part in ["check-id checkout-holder", "cargo test -p game", &format!("pid {}, ", std::process::id()), "Send the edit again word for word."] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert_eq!(game.story("a"), pairs(&[("start", ""), ("end", "refused at the cap")]));
    assert_eq!(game.windows_of("src/f0.rs").len(), 1, "it stays under way for the edit sent again");
}

#[test]
fn edits_of_two_agents_to_different_files_both_wait_and_both_land() {
    let game = Crate::new("wait-two");
    game.build_starts();
    thread::scope(|scope| {
        let edits = [("a", "src/f0.rs"), ("b", "src/f1.rs")].map(|(agent, file)| scope.spawn({
            let game = &game;
            move || game.edit(agent, file, LONG_MS)
        }));
        game.until_waiting(2);
        game.build_ends();
        for edit in edits {
            assert_eq!(edit.join().unwrap().refusal, None);
        }
    });
    for agent in ["a", "b"] {
        assert_eq!(game.story(agent), pairs(&[("start", ""), ("end", "landed")]));
    }
}

#[test]
fn a_second_writer_of_a_file_being_waited_for_is_refused_at_once() {
    let game = Crate::new("wait-same");
    game.build_starts();
    thread::scope(|scope| {
        let first = scope.spawn(|| game.edit("a", "src/f0.rs", LONG_MS));
        game.until_waiting(1);
        let text = game.edit("b", "src/f0.rs", LONG_MS).refusal.expect("one file, one writer");
        assert!(text.contains("waits to edit src/f0.rs") && !first.is_finished(), "{text}");
        game.build_ends();
        assert_eq!(first.join().unwrap().refusal, None);
    });
    assert_eq!(game.story("b"), pairs(&[("end", "refused for the same file")]));
    let refused = game.lines().into_iter().find(|line| line["agent"] == "b").unwrap();
    assert_eq!((&refused["waited_ms"], &refused["other"]), (&json!(0), &json!(["writer s|a"])));
}

#[test]
fn a_claimed_file_is_refused_at_once_under_a_build_and_logged() {
    let game = Crate::new("wait-claimed");
    assert_eq!(game.edit("a", "src/f0.rs", LONG_MS).refusal, None);
    assert!(game.lines().is_empty(), "an edit that neither waits nor is refused leaves no line");
    game.build_starts();
    let started = Instant::now();
    assert!(game.edit("b", "src/f0.rs", LONG_MS).refusal.expect("claimed").contains("has not committed it"));
    assert!(started.elapsed() < Duration::from_millis(LONG_MS / 2));
    assert_eq!(game.story("b"), pairs(&[("end", "refused for the same file")]));
}

#[test]
fn after_a_refusal_at_the_cap_the_rest_of_the_batch_does_not_land_without_it() {
    let game = Crate::new("wait-batch");
    game.build_starts();
    assert!(game.edit("a", "src/f0.rs", 0).refusal.is_some());
    let started = Instant::now();
    let text = game.edit("a", "src/f1.rs", LONG_MS).refusal.expect("half a batch");
    assert!(text.contains("KIT-T1281") && started.elapsed() < Duration::from_millis(LONG_MS / 2), "{text}");
    assert_eq!(game.story("a").last().unwrap(), &("end".to_string(), "refused for the batch".to_string()));
    // The first edit sent again waits, and after it the batch is whole.
    thread::scope(|scope| {
        let first = scope.spawn(|| game.edit("a", "src/f0.rs", LONG_MS));
        game.until_waiting(2);
        game.build_ends();
        assert_eq!(first.join().unwrap().refusal, None);
    });
    assert_eq!(game.edit("a", "src/f1.rs", LONG_MS).refusal, None);
}

/// KIT-T2581: the transcript gains the message's later edit while the first waits for a build; that one is of another
/// writer's file, so the first is refused when the build ends.
#[test]
fn a_held_edit_is_refused_after_its_wait_for_a_file_later_in_its_message() {
    let game = Crate::new("wait-message");
    assert_eq!(game.edit("b", "src/f1.rs", LONG_MS).refusal, None);
    game.build_starts();
    let id = "toolu_first";
    let line = |call: &str, file: &str| {
        let input = json!({ "file_path": game.temp.path(&format!("repo/{file}")) });
        json!({ "type": "assistant", "message": { "id": "m1", "content": [{ "type": "tool_use", "id": call, "name": "Edit", "input": input }] } }).to_string() + "\n"
    };
    let transcript = game.temp.write("agent-a.jsonl", &line(id, "src/f0.rs"));
    let call = game.call_reading((&transcript, id), SESSION, "a", "src/f0.rs", LONG_MS);
    let answer = thread::scope(|scope| {
        let waiting = scope.spawn(|| CHECK.run(&call).unwrap());
        game.until_waiting(1);
        game.temp.write("agent-a.jsonl", &(line(id, "src/f0.rs") +&line("later", "src/f1.rs")));
        game.build_ends();
        waiting.join().unwrap()
    });
    assert!(answer.refusal.expect("the message also edits b's file").contains("KIT-T2581"));
    assert_eq!(game.story("a").last().unwrap(), &("end".to_string(), "refused for the same file".to_string()));
}

#[test]
fn a_build_queued_before_the_edit_takes_the_file_before_it_lands() {
    let game = Crate::new("wait-handover");
    game.build_starts();
    game.queue_build("o|x");
    thread::scope(|scope| {
        let waiting = scope.spawn(|| game.edit("a", "src/f0.rs", LONG_MS));
        game.until_waiting(1);
        game.build_ends();
        thread::sleep(HELD);
        assert!(!waiting.is_finished(), "the queued build is due to take the file");
        game.build_starts();
        game.unqueue_build();
        thread::sleep(HELD);
        assert!(!waiting.is_finished(), "it now compiles the file");
        game.build_ends();
        assert_eq!(waiting.join().unwrap().refusal, None);
    });
}

#[test]
fn a_queued_build_that_never_takes_the_file_holds_the_edit_only_for_the_handover() {
    let game = Crate::new("wait-stuck-queue");
    game.build_starts();
    game.queue_build("o|x");
    thread::scope(|scope| {
        let waiting = scope.spawn(|| game.edit("a", "src/f0.rs", LONG_MS));
        game.until_waiting(1);
        game.build_ends();
        let freed = Instant::now();
        assert_eq!(waiting.join().unwrap().refusal, None);
        assert!(freed.elapsed() < Duration::from_millis(LONG_MS / 2), "{:?}", freed.elapsed());
    });
}

/// KIT-T2750: a build that asked between the first try and the resend is not ahead of the resend.
#[test]
fn a_resend_of_a_refused_edit_keeps_the_place_of_its_first_try() {
    let game = Crate::new("wait-place");
    game.build_starts();
    assert!(game.edit("a", "src/f0.rs", HELD.as_millis() as u64).is_refusal());
    game.queue_build_asked("o|y", "2026-01-02T03:04:20.000Z");
    let mut again = game.call(SESSION, "a", "src/f0.rs", LONG_MS);
    again.clock.now_ms += RESEND_MS;
    thread::scope(|scope| {
        let waiting = scope.spawn(|| CHECK.run(&again).unwrap());
        game.until_waiting(2);
        thread::sleep(HELD);
        assert_eq!(game.windows_of("src/f0.rs"), [TEST_NOW_MS as f64]);
        game.build_ends();
        let freed = Instant::now();
        assert_eq!(waiting.join().unwrap().refusal, None);
        assert!(freed.elapsed() < HANDED_OVER, "{:?}", freed.elapsed());
    });
}

#[test]
fn a_file_the_build_owner_changed_during_the_wait_refuses_the_waiting_edit() {
    let game = Crate::new("wait-changed");
    let repo = game.temp.path("repo");
    for args in [&["add", "-A"][..], &["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-qm", "one"]] {
        assert!(std::process::Command::new("git").args(args).current_dir(&repo).status().unwrap().success());
    }
    game.build_starts();
    let call = game.call(SESSION, "a", "src/f0.rs", LONG_MS);
    // What another check of the event learned of the tree before the wait.
    let _ = call.tree_state();
    thread::scope(|scope| {
        let waiting = scope.spawn(|| CHECK.run(&call).unwrap());
        game.until_waiting(1);
        // The other writer's edit passed before the build began.
        let theirs = game.call("o", "x", "src/f0.rs", LONG_MS);
        let tree = git_root_of_file(&game.temp.path("repo/src/f0.rs"), &theirs.env);
        let holders = Holders { dir: holders_dir(&theirs.env) };
        holders.claim_file(&Claim { tree: &tree, session: "o", agent: "x", label: "writer", rel: "src/f0.rs", head: "", now_ms: TEST_NOW_MS });
        game.temp.write("repo/src/f0.rs", "theirs();\n");
        game.build_ends();
        let text = waiting.join().unwrap().refusal.expect("one file, one writer");
        assert!(text.contains("has not committed it"), "{text}");
    });
    assert_eq!(game.story("a"), pairs(&[("start", ""), ("end", "refused for the same file")]));
}

#[test]
fn a_check_cut_off_lets_no_write_into_a_build() {
    let game = Crate::new("wait-cut");
    let call = game.call(SESSION, "a", "src/f0.rs", LONG_MS);
    assert!(!CHECK.at_limit(&call).is_refusal());
    for writer in ["o|x", "s|a", "s|"] {
        game.build_with(&[("writer", writer)]);
        assert!(CHECK.at_limit(&call).is_refusal(), "{writer}");
    }
}

#[test]
fn a_log_that_cannot_be_written_changes_no_verdict_and_is_a_fault() {
    let game = Crate::new("wait-nolog");
    game.temp.write("kit/build-log", "a file where the folder would be");
    game.build_starts();
    let refused = game.edit("a", "src/f0.rs", 0);
    assert!(refused.is_refusal());
    let landed = thread::scope(|scope| {
        let waiting = scope.spawn(|| game.edit("b", "src/f1.rs", LONG_MS));
        thread::sleep(HELD);
        game.build_ends();
        waiting.join().unwrap()
    });
    assert_eq!(landed.refusal, None);
    for answer in [refused, landed] {
        assert_eq!(answer.faults.iter().map(|fault| fault.check.as_str()).collect::<Vec<_>>(), ["edit-wait-log"]);
    }
}

#[test]
fn a_stopped_turn_claims_nothing_and_is_logged_as_stopped() {
    let game = Crate::new("wait-stopped");
    game.build_starts();
    let answer = thread::scope(|scope| {
        let waiting = scope.spawn(|| game.edit("a", "src/f0.rs", LONG_MS));
        game.until_waiting(1);
        note_stopped(&game.id_of("another", "src/f0.rs"));
        thread::sleep(HELD);
        assert!(!waiting.is_finished(), "another call was stopped");
        note_stopped(&game.id_of("a", "src/f0.rs"));
        // The build lets the file go in the same moment.
        game.build_ends();
        waiting.join().unwrap()
    });
    assert!(answer.refusal.expect("nothing is written").contains("the turn was stopped"));
    assert_eq!(game.story("a"), pairs(&[("start", ""), ("end", "stopped")]));
    let waited = game.lines()[1]["waited_ms"].as_i64().unwrap();
    assert!(waited < LONG_MS as i64 / 2, "it ended at its next look: {waited}");
    assert_eq!(game.windows_open_at("src/f0.rs", TEST_NOW_MS + waited), 0, "no build waits for it");
    assert_eq!(game.edit("b", "src/f0.rs", LONG_MS).refusal, None, "it claims nothing");
}

#[test]
fn a_turn_stopped_before_its_edit_waits_ends_at_the_first_look() {
    let game = Crate::new("wait-stopped-early");
    game.build_starts();
    note_stopped(&game.id_of("a", "src/f0.rs"));
    assert!(game.edit("a", "src/f0.rs", LONG_MS).refusal.expect("nothing is written").contains("the turn was stopped"));
    assert_eq!(game.story("a"), pairs(&[("start", ""), ("end", "stopped")]));
    assert!(game.lines()[1]["waited_ms"].as_u64().unwrap() < LONG_MS / 2);
}

#[test]
fn the_wait_ends_15_s_before_the_checks_limit() {
    let game = Crate::new("wait-margin");
    game.build_starts();
    let call = game.call(SESSION, "a", "src/f0.rs", HELD.as_millis() as u64);
    let limit = Duration::from_millis(MARGIN_MS) + HELD;
    let started = Instant::now();
    assert!(CHECK.run(&call).unwrap().is_refusal());
    assert!(started.elapsed() >= HELD && started.elapsed() < limit - Duration::from_millis(MARGIN_MS / 2), "{:?}", started.elapsed());
    let mut shorter = game.call(SESSION, "b", "src/f1.rs", LONG_MS);
    shorter.env.set("CLAUDE_KIT_EDIT_WAIT_S", "1");
    let started = Instant::now();
    assert!(CHECK.run(&shorter).unwrap().is_refusal());
    assert!(started.elapsed() >= Duration::from_secs(1) && started.elapsed() < Duration::from_millis(LONG_MS / 2), "{:?}", started.elapsed());
}

/// The other hooks wired to an edit.
struct Quiet(&'static str);

impl Check for Quiet {
    fn name(&self) -> &'static str {
        self.0
    }

    fn check_id(&self) -> &'static str {
        self.0
    }

    fn run(&self, _: &Call) -> Verdict {
        Ok(Answer::pass())
    }
}

#[test]
fn another_sessions_edit_is_answered_while_many_edits_wait() {
    static PRE_WRITE: Quiet = Quiet("pre-write");
    static LIVENESS: Quiet = Quiet("tree-liveness");
    static FREEZE: Quiet = Quiet("legacy-freeze-gate");
    static REGISTRY: Quiet = Quiet("registry-guard");
    let game = Crate::new("wait-many");
    static WIRING: Quiet = Quiet("live-wiring");
    static GATES_OFF: Quiet = Quiet("gates-off-notice");
    let runner = Runner::new(vec![&PRE_WRITE, &LIVENESS, CHECK, &FREEZE, &REGISTRY, &WIRING, &GATES_OFF]);
    game.build_starts();
    thread::scope(|scope| {
        let waiting: Vec<_> = (0..WAITERS)
            .map(|n| {
                let (game, runner) = (&game, &runner);
                scope.spawn(move || runner.answer(&game.call(SESSION, &format!("a{n}"), &format!("src/f{n}.rs"), LONG_MS)).unwrap())
            })
            .collect();
        game.until_waiting(WAITERS);
        let other = runner.answer(&game.call("other", "", "README.md", LONG_MS)).unwrap();
        assert_eq!(other.outcome.status, 0, "{}", other.outcome.stderr);
        assert!(waiting.iter().all(|one| !one.is_finished()), "it was answered while every edit still waited");
        thread::sleep(HELD);
        game.build_ends();
        for one in waiting {
            let answered = one.join().unwrap();
            assert_eq!(answered.outcome.status, 0, "{}", answered.outcome.stderr);
            // The wait is no slow run: the event took it, the check did not. What the check itself takes moves with the
            // load of the machine and is held to its budget by the tests of single edits.
            let ms = |hook: &str| answered.runs.iter().find(|run| run.hook == hook).expect("it ran").ms;
            assert!(ms(WHOLE_EVENT) - ms("holder-beat") >= HELD.as_secs_f64() * 1e3, "{:?}", answered.runs);
        }
    });
}
