//! `builds --run` on real commands, in a checkout and a build queue of the test's own.

mod checkout;

use std::path::Path;
use std::time::{Duration, Instant};

use checkout::Checkout;

/// Long enough that only its end by another hand explains a sooner one.
const LONG: &str = "sleep 60; echo late";

#[test]
fn a_run_gives_its_output_and_its_own_exit() {
    let at = Checkout::new("exit");
    let ran = at.builds(&["--run", "pwd; echo \"$CLAUDE_KIT_BUILD_WRITER $CLAUDE_KIT_RUN_WINDOW_END\"; type -p cargo; echo to-stderr >&2; (exit 3) | cat", "--out", "target/x.txt", "--timeout", "60"]);
    assert_eq!(ran.code, Some(3), "{}{}", ran.out, ran.err);
    let output = at.output("target/x.txt");
    let lines: Vec<&str> = output.lines().collect();
    assert!(lines[0].ends_with("/sub") && lines[1].starts_with("s1|a1 1") && lines[2].contains("bin/build-shims/cargo") && lines[3] == "to-stderr", "{output}");
    let record = at.record();
    assert_eq!((record["status"].as_str(), record["exit"].as_i64(), record["pipefail"].as_bool(), record["limitS"].as_i64()), (Some("ended"), Some(3), Some(true), Some(1200)));
    assert!(ran.out.contains("ended with exit 3 after") && ran.out.contains("to-stderr"), "{}", ran.out);

    let id = record["id"].as_str().expect("an id");
    let read = at.builds(&["--result", id]);
    assert_eq!((read.code, &read.out), (Some(3), &ran.out));
    let ended = at.builds(&["--ended", "3"]);
    assert!(ended.code == Some(0) && ended.out.starts_with(&format!("{id}  exit3  ")) && ended.out.contains("  a1  pwd;"), "{}", ended.out);
    let none = at.builds(&["--result", "run-none"]);
    assert!(none.code == Some(64) && none.out.contains("no such run record run-none"), "{}", none.out);
}

#[test]
fn a_run_outlives_the_call_and_its_own_session_ends_it() {
    let at = Checkout::new("cancel");
    let began = Instant::now();
    let left = at.builds(&["--run", LONG, "--out", "target/x.txt", "--timeout", "2"]);
    assert!(began.elapsed() < Duration::from_secs(30), "the run keeps no pipe of its caller open");
    assert!(left.code == Some(2) && left.out.contains("still running since") && left.out.contains("DO NOT ASK FOR ITS RESULT"), "{}{}", left.out, left.err);
    let id = at.record()["id"].as_str().expect("an id").to_string();

    let other = at.builds_as("s2|a9", &["--cancel", &id]);
    assert!(other.code == Some(64) && other.err.contains("started by another session"), "{}", other.err);
    let ended = at.builds_as("s1|", &["--cancel", &id]);
    assert!(ended.code == Some(0) && ended.out.contains("cancelled by s1| after"), "{}{}", ended.out, ended.err);
    assert_eq!((at.record()["exit"].as_i64(), at.output("target/x.txt").as_str()), (Some(130), ""));
    let again = at.builds(&["--cancel", &id]);
    assert!(again.code == Some(64) && again.err.contains("already ended (cancelled)"), "{}", again.err);
}

/// Differs from scripts/broker/detached-run.mjs, which outside Windows ends the shell alone and frees the folder at once.
#[test]
fn what_a_stopped_run_started_ends_before_its_folder_is_free() {
    let at = Checkout::new("tree");
    let beat = "mkdir -p out; (while :; do echo beat >> out/log; sleep 0.2; done) & cmake --build out >/dev/null 2>&1; wait";
    let left = at.builds(&["--run", beat, "--out", "target/a.txt", "--limit", "4", "--timeout", "30"]);
    assert!(left.out.contains("stopped at its 4 s limit"), "{}{}", left.out, left.err);
    let next = at.builds(&["--run", "wc -l < out/log; sleep 2; wc -l < out/log; cmake --build out >/dev/null 2>&1; true", "--out", "target/b.txt", "--timeout", "60"]);
    assert_eq!(next.code, Some(0), "{}", next.out);
    let output = at.output("target/b.txt");
    let counts: Vec<&str> = output.lines().filter(|line| !line.starts_with("[builds]")).collect();
    assert!(counts.len() == 2 && counts[0] == counts[1] && counts[0].trim() != "0", "{output}");
}

/// The shell between the script and what it started has ended, so no chain of parents leads to the grandchild.
#[test]
fn a_cancel_ends_what_the_script_started_however_deep_and_names_it() {
    let at = Checkout::new("orphan");
    // Escaped, so the innermost shell reads the counter and not the one that quotes it.
    let beats = "i=0; while [ \\$i -lt 150 ]; do echo beat >> out/log; sleep 0.2; i=\\$((i+1)); done";
    std::fs::write(at.0.join("sub/chain.sh"), format!("mkdir -p out\nsh -c 'sh -c \"{beats}\" >/dev/null 2>&1 &'\nsleep 60\n")).expect("the script");
    let left = at.builds(&["--run", "sh chain.sh", "--out", "target/a.txt", "--timeout", "5"]);
    assert!(left.out.contains("still running since"), "{}{}", left.out, left.err);
    let id = at.record()["id"].as_str().expect("an id").to_string();
    let ended = at.builds(&["--cancel", &id]);
    assert!(ended.code == Some(0) && ended.out.contains("stopped:"), "{}{}", ended.out, ended.err);
    let written = || at.output("out/log").lines().count();
    let before = written();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(before > 0 && written() == before, "it still runs: {before} then {}", written());
}

#[test]
fn a_run_past_its_limit_is_stopped() {
    let at = Checkout::new("limit");
    let ran = at.builds(&["--run", LONG, "--out", "target/x.txt", "--limit", "2", "--timeout", "50"]);
    assert!(ran.out.contains("stopped at its 2 s limit") && !at.output("target/x.txt").contains("late"), "{}{}", ran.out, ran.err);
    let log = std::fs::read_to_string(at.0.join("target/broker/finished.log")).expect("the log");
    assert!(log.contains(" timeout"), "{log}");
}

/// A command that says it waits for cores, as a build in the queue does, and starts at last.
const QUEUED: &str = "mkdir -p \"$CLAUDE_KIT_RUN_WAITING_DIR\"; note=\"$CLAUDE_KIT_RUN_WAITING_DIR/$(cat /proc/$$/winpid 2>/dev/null || echo $$)\"; \
    printf waiting > \"$note\"; sleep 6; printf running > \"$note\"; echo \"started, may queue $CLAUDE_KIT_BUILD_MAX_WAIT_S s\"";

#[test]
fn a_queued_run_keeps_its_place_past_its_limit() {
    let at = Checkout::new("queued");
    let ran = at.builds(&["--run", QUEUED, "--out", "target/x.txt", "--limit", "4", "--timeout", "60"]);
    assert_eq!((ran.code, at.output("target/x.txt").as_str()), (Some(0), "started, may queue 7200 s\n"), "{}{}", ran.out, ran.err);
}

#[test]
fn the_queued_run_of_a_stopped_agent_leaves_the_queue() {
    let at = Checkout::new("stopped");
    let transcript = at.0.join("claude/projects/p/s1/subagents/agent-a1.jsonl");
    std::fs::create_dir_all(transcript.parent().expect("a folder")).expect("made");
    std::fs::write(&transcript, "{\"type\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"[Request interrupted by user]\"}]}}\n").expect("written");
    let an_hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options().write(true).open(&transcript).expect("opened").set_modified(an_hour_ago).expect("dated");
    let ran = at.builds(&["--run", QUEUED, "--out", "target/x.txt", "--timeout", "60"]);
    assert!(ran.out.contains("cancelled by the kit, as its agent was stopped and not resumed") && !at.output("target/x.txt").contains("started"), "{}{}", ran.out, ran.err);
    assert!(at.builds(&["--ended", "1"]).out.contains("cancelled"));
}

#[test]
fn runs_that_build_one_folder_take_turns() {
    let at = Checkout::new("folder");
    let build = "mkdir -p out; echo start >> out/log; cmake --build out >/dev/null 2>&1; sleep 3; echo end >> out/log";
    std::thread::scope(|scope| {
        for file in ["target/a.txt", "target/b.txt"] {
            let at = &at;
            scope.spawn(move || at.builds(&["--run", build, "--out", file, "--timeout", "100"]));
        }
    });
    assert_eq!(at.output("out/log"), "start\nend\nstart\nend\n");
    assert!([at.output("target/a.txt"), at.output("target/b.txt")].concat().contains("[builds] waiting for build folder"));
}

#[test]
fn a_refused_call_starts_nothing() {
    let at = Checkout::new("refused");
    for (args, why) in [
        (&["--run"][..], "a command is required"),
        (&["--run", "true", "--limit", "5000"], "add --why"),
        (&["--cancel"], "a run id is required"),
        (&["--ended", "x"], "usage: builds --ended"),
    ] {
        let said = at.builds(args);
        assert!(said.code == Some(64) && said.err.contains(why), "{args:?}: {}", said.err);
    }
    assert!(!Path::new(&at.0.join("target/broker/runs")).exists());
    assert!(at.builds(&["--help"]).out.contains("builds --audit"));
}
