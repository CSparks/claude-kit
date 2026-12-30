//! `builds --run` on real commands, in a checkout and a build queue of the test's own.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use serde_json::Value;

const PROGRAM: &str = env!("CARGO_BIN_EXE_kit");
const WRITER_ENV: &str = "CLAUDE_KIT_BUILD_WRITER";
const WRITER: &str = "s1|a1";
/// Long enough that only its end by another hand explains a sooner one.
const LONG: &str = "sleep 60; echo late";

struct Checkout(PathBuf);

struct Said {
    out: String,
    err: String,
    code: Option<i32>,
}

impl Checkout {
    fn new(name: &str) -> Checkout {
        let root = std::env::temp_dir().join(format!("kit runs {name} {}", std::process::id()));
        std::fs::create_dir_all(root.join("sub")).expect("folder");
        assert!(Command::new("git").args(["init", "-q"]).current_dir(&root).status().expect("git").success());
        Checkout(root)
    }

    fn builds_as(&self, writer: &str, args: &[&str]) -> Said {
        let mut command = Command::new(PROGRAM);
        command.arg("builds").args(args).current_dir(self.0.join("sub"));
        for (name, folder) in [("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("CLAUDE_KIT_RUNTIME", "runtime"), ("CLAUDE_KIT_CACHE_DIR", "cache")] {
            command.env(name, self.0.join(folder));
        }
        command.env_remove("CLAUDECODE").env_remove("CLAUDE_CODE_SESSION_ID").env_remove("CARGO_LOG").env(WRITER_ENV, writer);
        let Output { stdout, stderr, status } = command.output().expect("started");
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        Said { out: text(&stdout), err: text(&stderr), code: status.code() }
    }

    fn builds(&self, args: &[&str]) -> Said {
        self.builds_as(WRITER, args)
    }

    /// The record of the only run.
    fn record(&self) -> Value {
        let folder = std::fs::read_dir(self.0.join("target/broker/runs")).expect("runs");
        let files: Vec<PathBuf> = folder.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|end| end == "json")).collect();
        let [file] = &files[..] else { panic!("one record expected: {files:?}") };
        serde_json::from_slice(&std::fs::read(file).expect("read")).expect("a record")
    }

    fn output(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join("sub").join(file)).unwrap_or_default()
    }
}

impl Drop for Checkout {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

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

#[test]
fn a_run_past_its_limit_is_stopped() {
    let at = Checkout::new("limit");
    let ran = at.builds(&["--run", LONG, "--out", "target/x.txt", "--limit", "2", "--timeout", "50"]);
    assert!(ran.out.contains("stopped at its 2 s limit") && !at.output("target/x.txt").contains("late"), "{}{}", ran.out, ran.err);
    let log = std::fs::read_to_string(at.0.join("target/broker/finished.log")).expect("the log");
    assert!(log.contains(" timeout"), "{log}");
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
