//! An edit that another writer's running build holds waits in the gate, lands when the build ends and is logged
//! (KIT-T2506). The wait is what the check's limit leaves past its judging margin, so a short limit keeps a test short.

use std::thread;
use std::time::{Duration, Instant};

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::{Answer, Call, Check, Runner, Verdict};
use hook_file_rules::broken_crates::Markers;
use hook_holder_beat::stopped::note_stopped;
use hook_holder_beat::CHECK;
use kit_base::paths::git_root_of_file;
use kit_broker::lock::hostname;
use kit_broker::slots::write_window::{window_for, Place};
use kit_shell::judges::shell_snapshot::content_hash_of;
use serde_json::{json, Value};
use tree_changes::turns_of;

const SESSION: &str = "s";
const SLOT: &str = "slots/slot-000";
const ROUND: &str = "slots/slot-000-round";
const WAITERS: usize = 8;
/// The check's judging margin: a limit of this and `ms` more lets an edit wait `ms`.
const MARGIN_MS: u64 = 15_000;
/// Longer than any test holds a build.
const LONG_MS: u64 = 20_000;
const HELD: Duration = Duration::from_millis(600);

struct Crate {
    temp: TempDir,
}

impl Crate {
    fn new(label: &str) -> Self {
        let temp = TempDir::new(label);
        temp.write("repo/Cargo.toml", "[package]\nname = \"game\"\n");
        let modules: String = (0..WAITERS).map(|n| format!("pub mod f{n};\n")).collect();
        temp.write("repo/src/lib.rs", &modules);
        for n in 0..WAITERS {
            temp.write(&format!("repo/src/f{n}.rs"), "x();\n");
        }
        temp.write("repo/README.md", "x\n");
        assert!(std::process::Command::new("git").args(["init", "-q"]).arg(temp.path("repo")).status().unwrap().success());
        Self { temp }
    }

    fn build_record(&self) -> Value {
        let repo = self.temp.path("repo");
        json!({ "host": hostname(), "pid": std::process::id(), "writer": "o|x", "by": "the other agent", "scope": [repo], "ts": "2026-01-02T03:04:00.000Z", "cwd": repo, "label": format!("{repo}: cargo test -p game") })
    }

    /// Another writer's build holds the crate.
    fn build_starts(&self) {
        self.temp.write(SLOT, &self.build_record().to_string());
    }

    /// Another writer's build waits for its turn, asked before any edit of the test.
    fn queue_build(&self) {
        self.temp.write("slots/queue/ticket", &self.build_record().to_string());
    }

    fn unqueue_build(&self) {
        std::fs::remove_file(self.temp.path("slots/queue/ticket")).unwrap();
    }

    fn build_ends(&self) {
        std::fs::remove_file(self.temp.path(SLOT)).unwrap();
    }

    /// Several writers share a build of the crate; the holds of its members may stand beside it.
    fn round_starts(&self) {
        let mut record = self.build_record();
        record["round"] = json!("r1");
        record["writer"] = json!("round|r1");
        self.temp.write(ROUND, &record.to_string());
    }

    fn round_ends(&self) {
        std::fs::remove_file(self.temp.path(ROUND)).unwrap();
    }

    /// `agent`'s edit of `file` is held as long as the round lasts, whatever let its edits into the build before.
    fn waits_for_the_round(&self, agent: &str, file: &str) {
        let before = self.lines().len();
        self.round_starts();
        thread::scope(|scope| {
            let waiting = scope.spawn(|| self.edit(agent, file, LONG_MS));
            self.until_waiting(1);
            thread::sleep(HELD);
            assert!(!waiting.is_finished(), "the round still compiles the file");
            self.round_ends();
            assert_eq!(waiting.join().unwrap().refusal, None);
        });
        let ended = self.lines().pop().unwrap();
        assert_eq!((before, &ended["outcome"], &ended["build"]["writer"]), (0, &json!("landed"), &json!("round|r1")));
    }

    /// The `tool_use_id` of an edit.
    fn id_of(&self, agent: &str, file: &str) -> String {
        self.temp.path(&format!("{agent}/{file}"))
    }

    /// An edit of `file` by `session`'s `agent`, allowed to wait `wait_ms`.
    fn call(&self, session: &str, agent: &str, file: &str, wait_ms: u64) -> Call {
        let temp = &self.temp;
        let input = json!({ "file_path": temp.path(&format!("repo/{file}")), "old_string": "x", "new_string": "y" });
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_use_id": self.id_of(agent, file), "session_id": session, "agent_id": agent, "tool_input": input });
        let mut call = TestCall::new(payload).cwd(&temp.path("repo")).kit_root(&temp.path("runtime/abc1234"));
        for name in ["PATH", "PATHEXT", "SystemRoot"] {
            if let Ok(value) = std::env::var(name) {
                call = call.env(name, &value);
            }
        }
        let folders = [("CLAUDE_KIT_TURN_STATE", "state"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("CLAUDE_KIT_REAP_STAMP_DIR", "kit"), ("USERPROFILE", "home"), ("HOME", "home")];
        for (name, folder) in folders {
            call = call.env(name, &temp.path(folder));
        }
        let limit = if wait_ms == 0 { 1 } else { MARGIN_MS + wait_ms };
        let mut call = call.env("CLAUDE_KIT_HOOK_LIMIT_MS", &limit.to_string()).build();
        call.env = call.env.for_event();
        call
    }

    fn edit(&self, agent: &str, file: &str, wait_ms: u64) -> Answer {
        CHECK.run(&self.call(SESSION, agent, file, wait_ms)).unwrap()
    }

    fn lines(&self) -> Vec<Value> {
        let files = std::fs::read_dir(self.temp.path("kit/build-log")).into_iter().flatten().flatten();
        let text: String = files.map(|file| std::fs::read_to_string(file.path()).unwrap()).collect();
        text.lines().map(|line| serde_json::from_str(line).expect("a whole line")).collect()
    }

    /// The `(event, outcome)` of each line of `agent`, in order.
    fn story(&self, agent: &str) -> Vec<(String, String)> {
        let text = |line: &Value, key: &str| line[key].as_str().unwrap_or("").to_string();
        self.lines().iter().filter(|line| line["agent"] == agent).map(|line| (text(line, "event"), text(line, "outcome"))).collect()
    }

    /// The begin times of the edit windows of `file`'s writers.
    fn windows_of(&self, file: &str) -> Vec<f64> {
        let files = std::fs::read_dir(self.temp.path("slots/windows")).into_iter().flatten().flatten();
        let windows = files.filter_map(|entry| serde_json::from_slice::<Value>(&std::fs::read(entry.path()).ok()?).ok());
        windows.filter(|window| window["file"].as_str().is_some_and(|path| path.ends_with(file))).filter_map(|window| window["begun"].as_f64()).collect()
    }

    /// The edit windows of `file` a build that asks at `now_ms` still sees.
    fn windows_open_at(&self, file: &str, now_ms: i64) -> usize {
        let env = &self.call(SESSION, "", file, 0).env;
        let repo = self.temp.path("repo");
        usize::from(window_for(&self.temp.path(&format!("repo/{file}")), now_ms, Place { cwd: &repo, env }).unwrap().is_some())
    }

    fn until_waiting(&self, lines: usize) {
        let started = Instant::now();
        while self.lines().iter().filter(|line| line["event"] == "start").count() < lines {
            assert!(started.elapsed() < Duration::from_millis(LONG_MS), "no edit waits");
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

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
    assert!(u64::from(CHECK.budget_for(&call).ms) >= waited, "the wait is in the run's budget");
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
    for part in ["check-id checkout-holder", "cargo test -p game", &format!("pid {}, ", std::process::id()), "Send the edit again."] {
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

#[test]
fn a_build_queued_before_the_edit_takes_the_file_before_it_lands() {
    let game = Crate::new("wait-handover");
    game.build_starts();
    game.queue_build();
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
    game.queue_build();
    thread::scope(|scope| {
        let waiting = scope.spawn(|| game.edit("a", "src/f0.rs", LONG_MS));
        game.until_waiting(1);
        game.build_ends();
        let freed = Instant::now();
        assert_eq!(waiting.join().unwrap().refusal, None);
        assert!(freed.elapsed() < Duration::from_millis(LONG_MS / 2), "{:?}", freed.elapsed());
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
        assert_eq!(CHECK.run(&game.call("o", "x", "src/f0.rs", LONG_MS)).unwrap().refusal, None, "a build holds nothing from its own writer");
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
    game.build_starts();
    assert!(CHECK.at_limit(&call).is_refusal());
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

#[test]
fn a_members_own_edit_waits_for_its_round() {
    let game = Crate::new("wait-member");
    let mut own = game.build_record();
    own["writer"] = json!("s|a");
    game.temp.write(SLOT, &own.to_string());
    assert_eq!(game.edit("a", "src/f0.rs", LONG_MS).refusal, None, "its own build alone holds nothing from it");
    game.waits_for_the_round("a", "src/f1.rs");
}

#[test]
fn a_continued_batch_waits_for_a_round() {
    let game = Crate::new("wait-continued");
    let call = game.call(SESSION, "a", "src/f0.rs", LONG_MS);
    let tree = git_root_of_file(&game.temp.path("repo/src/f0.rs"), &call.env);
    let landed = json!({ "p": "src/f7.rs", "h": content_hash_of(&tree, "src/f7.rs"), "ts": TEST_NOW_MS - 6_000, "w": "s|a" });
    turns_of(&call).append_record(&tree, "toolwrites", &landed);
    game.build_starts();
    assert_eq!(game.edit("a", "src/f0.rs", LONG_MS).refusal, None, "the rest of a landed batch enters a plain build");
    assert!(game.lines().is_empty(), "without a wait");
    game.build_ends();
    game.waits_for_the_round("a", "src/f1.rs");
}

#[test]
fn a_writer_that_repairs_its_own_break_waits_for_a_round_and_not_for_the_build_beside_it() {
    let game = Crate::new("wait-repair");
    let markers = Markers::of(&game.call(SESSION, "a", "src/f0.rs", LONG_MS).env);
    let at = "2026-01-02T03:03:00.000Z";
    std::fs::create_dir_all(&markers.dir).unwrap();
    std::fs::write(format!("{}/one.json", markers.dir), json!({ "crate": game.temp.path("repo"), "writer": "s|a", "since": at, "checkedAt": at }).to_string()).unwrap();
    game.build_starts();
    assert_eq!(game.edit("a", "src/f0.rs", LONG_MS).refusal, None, "a repair enters a plain build");
    assert!(game.lines().is_empty(), "without a wait");
    game.waits_for_the_round("a", "src/f1.rs");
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
    let runner = Runner::new(vec![&PRE_WRITE, &LIVENESS, CHECK, &FREEZE, &REGISTRY]);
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
        game.build_ends();
        for one in waiting {
            let answered = one.join().unwrap();
            assert_eq!(answered.outcome.status, 0, "{}", answered.outcome.stderr);
            assert!(answered.runs.iter().filter(|run| run.hook == "holder-beat").all(|run| !run.is_over()), "a wait is no slow run: {:?}", answered.runs);
        }
    });
}
