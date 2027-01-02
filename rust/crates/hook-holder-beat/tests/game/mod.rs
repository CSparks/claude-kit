//! A crate in a repo of its own, the builds that hold it and the edits of its files. The wait is what the check's limit
//! leaves past its judging margin, so a short limit keeps a test short.
#![allow(dead_code)]

use std::thread;
use std::time::{Duration, Instant};

use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Call};
use hook_holder_beat::CHECK;
use kit_broker::lock::hostname;
use kit_broker::slots::write_window::{window_for, Place};
use serde_json::{json, Value};

pub const SESSION: &str = "s";
pub const WAITERS: usize = 8;
/// The check's judging margin: a limit of this and `ms` more lets an edit wait `ms`.
pub const MARGIN_MS: u64 = 15_000;
/// Longer than any test holds a build.
pub const LONG_MS: u64 = 20_000;
pub const HELD: Duration = Duration::from_millis(600);
const SLOT: &str = "slots/slot-000";
const ROUND: &str = "slots/slot-000-round";
const TICKET: &str = "slots/queue/ticket";

pub struct Crate {
    pub temp: TempDir,
}

impl Crate {
    pub fn new(label: &str) -> Self {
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

    /// The record of another writer's build, with `fields` instead of its own.
    fn record(&self, fields: &[(&str, &str)]) -> String {
        let repo = self.temp.path("repo");
        let mut record = json!({ "host": hostname(), "pid": std::process::id(), "writer": "o|x", "by": "the other agent", "scope": [repo], "ts": "2026-01-02T03:04:00.000Z", "cwd": repo, "label": format!("{repo}: cargo test -p game") });
        fields.iter().for_each(|(key, value)| record[*key] = json!(value));
        record.to_string()
    }

    /// Another writer's build holds the crate.
    pub fn build_starts(&self) {
        self.build_with(&[]);
    }

    pub fn build_with(&self, fields: &[(&str, &str)]) {
        self.temp.write(SLOT, &self.record(fields));
    }

    pub fn build_ends(&self) {
        std::fs::remove_file(self.temp.path(SLOT)).unwrap();
    }

    /// A build of `writer` waits for its turn, asked before any edit of the test.
    pub fn queue_build(&self, writer: &str) {
        self.temp.write(TICKET, &self.record(&[("writer", writer)]));
    }

    /// A build of `writer` that asked at `ts` waits for its turn.
    pub fn queue_build_asked(&self, writer: &str, ts: &str) {
        self.temp.write(TICKET, &self.record(&[("writer", writer), ("ts", ts)]));
    }

    /// A queued build that stands aside for an edit (kit-build's `edits_first`).
    pub fn queue_yielding_build(&self, writer: &str) {
        self.temp.write(TICKET, &self.record(&[("writer", writer), ("yieldsToEdits", "true")]));
    }

    pub fn unqueue_build(&self) {
        std::fs::remove_file(self.temp.path(TICKET)).unwrap();
    }

    /// Several writers share a build of the crate; the holds of its members may stand beside it.
    pub fn round_starts(&self) {
        self.temp.write(ROUND, &self.record(&[("round", "r1"), ("writer", "round|r1")]));
    }

    pub fn round_ends(&self) {
        std::fs::remove_file(self.temp.path(ROUND)).unwrap();
    }

    /// `agent`'s edit of `file` is held as long as the build runs, and lands after it.
    pub fn waits_for_the_build(&self, agent: &str, file: &str) {
        let before = self.lines().len();
        thread::scope(|scope| {
            let waiting = scope.spawn(|| self.edit(agent, file, LONG_MS));
            thread::sleep(HELD);
            let entered = waiting.is_finished();
            self.build_ends();
            assert!(!entered, "the edit landed in the running build");
            assert_eq!(waiting.join().unwrap().refusal, None);
        });
        let events: Vec<Value> = self.lines()[before..].iter().map(|line| json!([line["event"], line["outcome"]])).collect();
        assert_eq!(events, [json!(["start", null]), json!(["end", "landed"])]);
    }

    /// The `tool_use_id` of an edit.
    pub fn id_of(&self, agent: &str, file: &str) -> String {
        self.temp.path(&format!("{agent}/{file}"))
    }

    /// An edit of `file` by `session`'s `agent`, allowed to wait `wait_ms`.
    pub fn call(&self, session: &str, agent: &str, file: &str, wait_ms: u64) -> Call {
        self.call_reading(("", &self.id_of(agent, file)), session, agent, file, wait_ms)
    }

    /// `call`, as the call `id` of the transcript at `transcript`.
    pub fn call_reading(&self, (transcript, id): (&str, &str), session: &str, agent: &str, file: &str, wait_ms: u64) -> Call {
        let temp = &self.temp;
        let input = json!({ "file_path": temp.path(&format!("repo/{file}")), "old_string": "x", "new_string": "y" });
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_use_id": id, "session_id": session, "agent_id": agent, "tool_input": input, "transcript_path": transcript });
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

    pub fn edit(&self, agent: &str, file: &str, wait_ms: u64) -> Answer {
        CHECK.run(&self.call(SESSION, agent, file, wait_ms)).unwrap()
    }

    pub fn lines(&self) -> Vec<Value> {
        let files = std::fs::read_dir(self.temp.path("kit/build-log")).into_iter().flatten().flatten();
        let text: String = files.map(|file| std::fs::read_to_string(file.path()).unwrap()).collect();
        text.lines().map(|line| serde_json::from_str(line).expect("a whole line")).collect()
    }

    /// The `(event, outcome)` of each line of `agent`, in order.
    pub fn story(&self, agent: &str) -> Vec<(String, String)> {
        let text = |line: &Value, key: &str| line[key].as_str().unwrap_or("").to_string();
        self.lines().iter().filter(|line| line["agent"] == agent).map(|line| (text(line, "event"), text(line, "outcome"))).collect()
    }

    /// The begin times of the edit windows of `file`'s writers.
    pub fn windows_of(&self, file: &str) -> Vec<f64> {
        let files = std::fs::read_dir(self.temp.path("slots/windows")).into_iter().flatten().flatten();
        let windows = files.filter_map(|entry| serde_json::from_slice::<Value>(&std::fs::read(entry.path()).ok()?).ok());
        windows.filter(|window| window["file"].as_str().is_some_and(|path| path.ends_with(file))).filter_map(|window| window["begun"].as_f64()).collect()
    }

    /// The edit windows of `file` a build that asks at `now_ms` still sees.
    pub fn windows_open_at(&self, file: &str, now_ms: i64) -> usize {
        let env = &self.call(SESSION, "", file, 0).env;
        let repo = self.temp.path("repo");
        usize::from(window_for(&self.temp.path(&format!("repo/{file}")), now_ms, Place { cwd: &repo, env }).unwrap().is_some())
    }

    pub fn until_waiting(&self, lines: usize) {
        let started = Instant::now();
        while self.lines().iter().filter(|line| line["event"] == "start").count() < lines {
            assert!(started.elapsed() < Duration::from_millis(LONG_MS), "no edit waits");
            thread::sleep(Duration::from_millis(20));
        }
    }
}

pub fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}
