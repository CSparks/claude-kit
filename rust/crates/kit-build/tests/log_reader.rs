//! `kit-build log`: the build log read back as plain lines, and what of it could not be read.
#![cfg(windows)]

mod support;

use kit_broker::slots::iso_time::iso_string;
use serde_json::{json, Value};
use support::{kit_root, Fixture};

const S: i64 = 1000;
const H: i64 = 3600 * S;
const TREE: &str = "D:/dev/game";

/// A log whose first record is `ago_ms` old.
struct Log {
    at: Fixture,
    from: i64,
}

impl Log {
    fn new(name: &str, ago_ms: i64) -> Log {
        Log { at: Fixture::new(name, 4), from: kit_base::clock::Clock::system().now_ms - ago_ms }
    }

    fn ts(&self, after_ms: i64) -> String {
        iso_string(self.from + after_ms)
    }

    /// The time of day the reader shows.
    fn clock(&self, after_ms: i64) -> String {
        self.ts(after_ms)[11..19].to_string()
    }

    /// Adds `line` to the file of the day it falls on.
    fn add(&self, after_ms: i64, line: &str) {
        let rel = format!("state/build-log/{}.jsonl", &self.ts(after_ms)[..10]);
        let before = std::fs::read_to_string(self.at.path(&rel)).unwrap_or_default();
        self.at.write(&rel, &format!("{before}{line}\n"));
    }

    fn build(&self, id: &str, agent: &str, asked: i64, end: Option<(i64, Value)>) {
        let of = json!({ "kind": "build", "id": id, "project": "game", "tree": TREE, "command": format!("cargo test --lib {id}"), "writer": format!("0123456789ab|{agent}") });
        let mut start = of.clone();
        (start["event"], start["ts"]) = ("start".into(), self.ts(asked).into());
        self.add(asked, &start.to_string());
        if let Some((at, more)) = end {
            let mut line = of;
            (line["event"], line["ts"], line["asked"]) = ("end".into(), self.ts(at).into(), self.ts(asked).into());
            line.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            self.add(at, &line.to_string());
        }
    }

    fn edit(&self, id: &str, event: &str, asked: i64, more: Value) {
        let mut line = json!({ "kind": "edit", "id": id, "event": event, "start": self.ts(asked), "project": "game", "tree": TREE, "session": "0123456789ab", "agent": "", "file": "src/lib.rs" });
        line.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.add(asked, &line.to_string());
    }

    fn said(&self, args: &[&str]) -> String {
        let run = self.at.reader(args).output().unwrap();
        assert_eq!(run.status.code(), Some(0), "{}", String::from_utf8_lossy(&run.stderr));
        String::from_utf8(run.stdout).unwrap()
    }
}

/// The line of `said` that holds `part`.
fn line<'a>(said: &'a str, part: &str) -> &'a str {
    let found: Vec<&str> = said.lines().filter(|line| line.contains(part)).collect();
    assert_eq!(found.len(), 1, "one line with {part}:\n{said}");
    found[0]
}

fn round(leads: bool) -> Value {
    json!({ "id": "one", "members": 3, "leads": leads })
}

/// One of each: a shared build, its members, a failed one, one that gave up, one with no end.
fn builds(log: &Log) {
    let compiled = |from: i64, to: i64| json!({ "compile_start": log.ts(from), "compile_end": log.ts(to) });
    let with = |mut more: Value, fields: Value| {
        more.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        more
    };
    log.build("one", "lead", 0, Some((42 * S, with(compiled(S, 42 * S), json!({ "waited_ms": 0, "result": "ok", "exit": 0, "round": round(true) })))));
    let waited = |folder: i64| json!({ "waited_ms": folder, "wait_by": { "folder": folder, "edit": 0, "cores": 0 } });
    log.build("two", "mate", 2 * S, Some((44 * S, with(waited(40 * S), json!({ "result": "failed", "exit": 101, "failed_in": "run", "round": round(false), "compiled_again": false })))));
    log.build("three", "late", 3 * S, Some((90 * S, with(waited(41 * S), json!({ "result": "ok", "exit": 0, "round": round(false), "compiled_again": true })))));
    let broken = json!({ "waited_ms": 0, "result": "failed", "exit": 101, "failed_in": "compile", "error": "error[E0308]: mismatched\u{1b}[31m types" });
    log.build("four", "", 100 * S, Some((130 * S, with(compiled(101 * S, 130 * S), broken))));
    log.build("five", "tired", 200 * S, Some((500 * S, json!({ "waited_ms": 280 * S, "wait_by": { "cores": 200 * S, "edit": 80 * S }, "result": "gave up", "exit": 75 }))));
    log.build("six", "gone", 600 * S, None);
}

#[test]
fn a_build_shows_its_wait_its_compile_whether_it_was_shared_and_its_result() {
    let log = Log::new("reader-builds", H);
    builds(&log);
    let said = log.said(&[]);
    let expected = [
        format!("{}  game  agent lead, `cargo test --lib one`: waited 0 s; compiled 41 s, shared by 3 builds, this one compiled; ok", log.clock(0)),
        format!("{}  game  agent mate, `cargo test --lib two`: waited 40 s for the build before it; shared the compile of agent lead; failed in the run, exit 101", log.clock(2 * S)),
        format!("{}  game  agent late, `cargo test --lib three`: waited 41 s for the build before it; shared the compile of agent lead but compiled again; ok", log.clock(3 * S)),
        format!("{}  game  session 01234567, `cargo test --lib four`: waited 0 s; compiled 29 s, not shared; failed in the compile, exit 101: error[E0308]: mismatched [31m types", log.clock(100 * S)),
        format!("{}  game  agent tired, `cargo test --lib five`: waited 4 min 40 s (3 min 20 s for cores, 1 min 20 s for an edit); not shared; gave up, exit 75", log.clock(200 * S)),
        format!("{}  game  agent gone, `cargo test --lib six`: no end recorded", log.clock(600 * S)),
    ];
    let shown: Vec<&str> = said.lines().filter(|line| line.contains("cargo test")).collect();
    assert_eq!(shown, expected, "{said}");
    assert!(line(&said, "6 builds").contains("6 builds: 2 ok, 2 failed, 1 gave up, 1 with no end recorded"), "{said}");
    assert!(line(&said, "builds waited").contains("builds waited 6 min 1 s in all, 4 min 40 s the longest; compiled 1 min 10 s in all; 3 shared a compile, 1 of them compiled again"), "{said}");
}

#[test]
fn an_edit_shows_who_waited_for_which_build_how_long_and_how_it_ended() {
    let log = Log::new("reader-edits", H);
    let build = |agent: &str, command: &str, record: &str| json!({ "command": command, "writer": format!("0123456789ab|{agent}"), "record": record });
    log.edit("a", "start", 0, json!({ "build": build("lead", "cargo test --lib one", "slot-1") }));
    // The build that let the file go is the shared one the first build opened.
    log.edit("a", "end", 0, json!({ "end": log.ts(40 * S), "waited_ms": 40 * S, "outcome": "landed", "build": { "command": "cargo test --no-run", "writer": "round|1", "record": "slot-1-round" } }));
    log.edit("b", "start", 50 * S, json!({ "agent": "smith", "build": build("lead", "cargo check", "slot-2") }));
    log.edit("b", "end", 50 * S, json!({ "agent": "smith", "waited_ms": 240 * S, "outcome": "refused at the cap", "build": build("mate", "cargo build", "slot-3") }));
    log.edit("c", "end", 60 * S, json!({ "waited_ms": 0, "outcome": "refused for the same file", "other": ["writer x|y"] }));
    log.edit("d", "end", 70 * S, json!({ "waited_ms": 0, "outcome": "landed: the build is past its compile phase", "build": build("lead", "cargo run", "slot-4") }));
    log.edit("e", "start", 80 * S, json!({ "build": build("lead", "cargo bench", "slot-5") }));
    let said = log.said(&[]);
    let expected = [
        format!("{}  game  session 01234567, edit of src/lib.rs: waited 40 s for `cargo test --lib one` of agent lead; landed", log.clock(0)),
        format!("{}  game  agent smith, edit of src/lib.rs: waited 4 min for `cargo check` of agent lead, then `cargo build` of agent mate; refused at the cap", log.clock(50 * S)),
        format!("{}  game  session 01234567, edit of src/lib.rs: did not wait; refused for the same file (writer x|y)", log.clock(60 * S)),
        format!("{}  game  session 01234567, edit of src/lib.rs: did not wait beside `cargo run` of agent lead; landed: the build is past its compile phase", log.clock(70 * S)),
        format!("{}  game  session 01234567, edit of src/lib.rs: waits for `cargo bench` of agent lead; no end recorded", log.clock(80 * S)),
    ];
    let shown: Vec<&str> = said.lines().filter(|line| line.contains("edit of")).collect();
    assert_eq!(shown, expected, "{said}");
    let totals = line(&said, "5 edits");
    assert!(totals.contains("5 edits held or refused, or let in beside a build: 2 landed, 2 refused, 1 with no end recorded"), "{said}");
    assert!(line(&said, "edits waited").contains("edits waited 4 min 40 s in all, 4 min the longest"), "{said}");
}

#[test]
fn a_line_that_does_not_parse_is_counted_and_named() {
    let log = Log::new("reader-torn", H);
    log.add(0, "{\"kind\":\"edit\",\"id\":");
    log.add(S, &json!({ "kind": "moon", "id": "x", "ts": log.ts(S) }).to_string());
    log.add(2 * S, &json!({ "kind": "build", "event": "end", "ts": "never", "id": "y" }).to_string());
    log.build("one", "a", 3 * S, Some((4 * S, json!({ "result": "ok", "exit": 0, "waited_ms": 0 }))));
    let said = log.said(&["--failed"]);
    assert!(line(&said, "could not be read").contains("3 lines could not be read"), "{said}");
    for (part, why) in [("line 1:", "not JSON"), ("line 2:", "kind `moon`"), ("line 3:", "no time")] {
        assert!(line(&said, part).contains(why), "{said}");
    }
    let clean = Log::new("reader-clean", H);
    clean.build("one", "a", 0, None);
    assert!(clean.said(&[]).contains("0 lines could not be read"));
}

#[test]
fn since_project_and_failed_choose_what_is_shown() {
    let log = Log::new("reader-choice", 30 * H);
    log.build("old", "a", 0, Some((S, json!({ "result": "failed", "exit": 1 }))));
    // Asked for before the span and ended inside it, its start line in an older file.
    log.build("across", "a", S, Some((28 * H + 30 * 60 * S, json!({ "result": "ok", "exit": 0 }))));
    log.build("new", "a", 29 * H, Some((29 * H + S, json!({ "result": "failed", "exit": 1 }))));
    let other = json!({ "kind": "build", "event": "handed-over", "id": "h", "ts": log.ts(29 * H), "project": "yard", "cwd": "D:\\dev\\Game\\yard", "command": "cargo clean", "why": "it does not carry out cargo clean yet" });
    log.add(29 * H, &other.to_string());
    log.add(29 * H, &json!({ "kind": "build", "event": "fell-back", "id": "f", "ts": log.ts(29 * H), "project": "moon", "why": "kit-build is not there" }).to_string());

    let has = |args: &[&str]| {
        let said = log.said(args);
        ["lib old", "lib across", "lib new", "cargo clean", "is not there"].map(|part| said.lines().any(|line| line.contains(part)))
    };
    assert_eq!(has(&[]), [false, true, true, true, true], "a day by default");
    assert_eq!(has(&["--since", "2h"]), [false, true, true, true, true]);
    assert_eq!(has(&["--since=70m"]), [false, false, true, true, true]);
    assert_eq!(has(&["--since", "2d"]), [true, true, true, true, true]);
    assert_eq!(has(&["GAME"]), [false, true, true, true, false], "a folder inside the project counts to it");
    assert_eq!(has(&["D:\\dev\\game\\yard\\", "--since", "2d"]), [false, false, false, true, false]);
    assert_eq!(has(&["--failed"]), [false, false, true, false, true]);
    let failed = log.said(&["game", "--failed"]);
    assert!(line(&failed, "2 builds").contains("2 builds: 1 ok, 1 failed"), "the totals are of all of them: {failed}");
    assert!(line(&failed, "handed").contains("1 call handed to the Node runner, whose builds this log does not hold"), "{failed}");
}

#[test]
fn a_word_it_does_not_know_and_an_empty_log_are_said() {
    let log = Log::new("reader-usage", H);
    assert!(log.said(&[]).contains("nothing recorded"));
    for args in [&["--since", "soon"][..], &["--since"], &["--loud"], &["one", "two"]] {
        let run = log.at.reader(args).output().unwrap();
        assert_eq!(run.status.code(), Some(64), "{args:?}");
        assert!(String::from_utf8_lossy(&run.stderr).contains("builds --log [<project>] [--since 2h] [--failed]"));
    }
}

#[test]
fn the_builds_command_hands_the_call_over() {
    let log = Log::new("reader-builds-command", H);
    builds(&log);
    let run = |program: &str| {
        let mut run = std::process::Command::new("node");
        run.arg(format!("{}/scripts/broker/build-status.mjs", kit_root())).args(["game", "--log", "--failed"]).env_clear().envs(log.at.env.iter());
        run.env("CLAUDE_KIT_BUILD_PROGRAM", program).output().unwrap()
    };
    let ran = run(env!("CARGO_BIN_EXE_kit-build"));
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stdout).lines().skip(1).collect::<Vec<_>>()), (Some(0), log.said(&["game", "--failed"]).lines().skip(1).collect()));
    let missing = run("D:/no-such/kit-build.exe");
    assert!(missing.status.code() != Some(0) && String::from_utf8_lossy(&missing.stderr).contains("D:/no-such/kit-build.exe"));
}
