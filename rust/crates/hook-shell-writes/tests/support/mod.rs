//! A repo with its own build slots and log, and the shell calls made in it.
#![allow(dead_code)]

use std::thread;
use std::time::{Duration, Instant};

use hook_core::testing::TestCall;
use hook_core::Call;
use kit_base::Clock;
use kit_broker::lock::hostname;
use kit_store::frameworks::turn_writes::session_writes;
use serde_json::{json, Value};
use tree_changes::testing::Repo;

pub const SESSION: &str = "s";
pub const AGENT: &str = "a";
/// Longer than any test holds a build.
pub const LONG_MS: u64 = 20_000;
pub const HELD: Duration = Duration::from_millis(600);
/// The check's judging margin: a limit of this and `ms` more lets a call wait `ms`.
const MARGIN_MS: u64 = 15_000;
const SLOT: &str = "slots/slot-000";

pub struct Game {
    pub repo_files: Repo,
}

impl Game {
    pub fn new() -> Game {
        let mut repo_files = Repo::new();
        for (name, below) in [("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("CLAUDE_KIT_REAP_STAMP_DIR", "kit")] {
            let folder = repo_files.dir.path(below);
            repo_files.env.set(name, &folder);
        }
        Game { repo_files }
    }

    pub fn repo(&self) -> String {
        self.repo_files.root()
    }

    /// A repo of its own below this one, with a crate folder.
    pub fn submodule(&self, name: &str) {
        self.repo_files.write(&format!("{name}/crates/a/src/lib.rs"), "\n");
        let folder = self.repo_files.dir.path(&format!("repo/{name}"));
        assert!(std::process::Command::new("git").args(["init", "-q"]).arg(folder).status().unwrap().success());
    }

    fn record(&self, scope: &[&str], fields: &[(&str, &str)]) -> String {
        let repo = self.repo();
        let mut record = json!({ "host": hostname(), "pid": std::process::id(), "writer": "o|x", "by": "the other agent", "scope": scope, "ts": "2026-01-02T03:04:00.000Z", "cwd": repo, "label": "cargo test -p game" });
        fields.iter().for_each(|(key, value)| record[*key] = json!(value));
        record.to_string()
    }

    /// A build of `scope` compiles.
    pub fn hold(&self, scope: &[&str]) {
        self.repo_files.dir.write(SLOT, &self.record(scope, &[]));
    }

    pub fn build_starts(&self) {
        self.hold(&[&self.repo()]);
    }

    pub fn build_ends(&self) {
        std::fs::remove_file(self.repo_files.dir.path(SLOT)).unwrap();
    }

    pub fn queue_build_asked_later(&self) {
        let later = kit_broker::slots::iso_time::iso_string(Clock::system().now_ms + LONG_MS as i64);
        let repo = self.repo();
        self.repo_files.dir.write("slots/queue/ticket", &self.record(&[&repo], &[("ts", &later)]));
    }

    /// A shell call, allowed to wait `wait_ms`.
    pub fn call(&self, event: &str, command: &str, id: &str, wait_ms: u64) -> Call {
        self.call_of("Bash", event, command, id, wait_ms)
    }

    pub fn call_of(&self, tool: &str, event: &str, command: &str, id: &str, wait_ms: u64) -> Call {
        let payload = json!({
            "hook_event_name": event, "session_id": SESSION, "agent_id": AGENT, "tool_use_id": id, "tool_name": tool,
            "tool_input": { "command": command }, "tool_response": {},
        });
        let mut call = TestCall::new(payload).cwd(&self.repo_files.dir.path("repo")).now_ms(Clock::system().now_ms).build();
        let mut env = self.repo_files.env.clone();
        let limit = if wait_ms == 0 { 1 } else { MARGIN_MS + wait_ms };
        env.set("CLAUDE_KIT_HOOK_LIMIT_MS", &limit.to_string());
        call.env = env.for_event();
        call.deadline = Instant::now() + Duration::from_millis(limit);
        call
    }

    fn files(&self, below: &str) -> Vec<Value> {
        let files = std::fs::read_dir(self.repo_files.dir.path(below)).into_iter().flatten().flatten();
        files.filter_map(|entry| serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok()).collect()
    }

    /// The marks of commands and edits on their way.
    pub fn marked(&self) -> Vec<Value> {
        self.files("slots/admitted")
    }

    pub fn log_dir(&self) -> String {
        self.repo_files.dir.path("kit/build-log")
    }

    pub fn log_text(&self) -> String {
        let files = std::fs::read_dir(self.log_dir()).into_iter().flatten().flatten();
        files.map(|file| std::fs::read_to_string(file.path()).unwrap()).collect()
    }

    /// `kind event outcome` of each log line.
    pub fn events(&self) -> Vec<String> {
        let lines = self.log_text();
        let lines = lines.lines().map(|line| serde_json::from_str::<Value>(line).expect("a whole line"));
        lines.map(|line| ["kind", "event", "outcome"].map(|key| line[key].as_str().unwrap_or("").to_string()).join(" ")).collect()
    }

    pub fn until_logged(&self, event: &str) {
        let started = Instant::now();
        while !self.log_text().contains(&format!("\"event\":\"{event}\"")) {
            assert!(started.elapsed() < Duration::from_millis(LONG_MS), "nothing waits");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// The files the session is credited with.
    pub fn credited(&self) -> Vec<String> {
        let turns = tree_changes::turns_of(&self.call("PostToolUse", "x", "x", LONG_MS));
        let mut files = session_writes(&turns, &self.repo(), SESSION);
        files.sort();
        files
    }
}
