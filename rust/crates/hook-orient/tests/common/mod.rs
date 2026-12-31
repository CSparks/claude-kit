//! A throwaway project, home and store for one test.

#![allow(dead_code)]

use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use kit_background_facts::{Facts, Job};
use serde_json::{json, Value};

pub const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
pub static NEVER: Facts = Facts::starting_with(|_| {});
pub static NOW: Facts = Facts::starting_with(Job::run);
/// The wait of a start that is to have every section, however busy the machine.
pub const PATIENT: std::time::Duration = std::time::Duration::from_secs(60);

pub struct Fixture {
    pub dir: TempDir,
}

impl Fixture {
    pub fn new(label: &str) -> Fixture {
        let dir = TempDir::new(label);
        dir.write("repo/.ai/config.yml", "key: TS\n");
        dir.write("home/.claude/.keep", "");
        dir.write("state/.keep", "");
        Fixture { dir }
    }

    pub fn git(&self, args: &[&str]) {
        let done = Command::new("git").arg("-C").arg(self.dir.path("repo")).args(args).output().expect("git runs");
        assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    }

    pub fn call_of(&self, payload: Value) -> TestCall {
        let mut call = TestCall::new(payload)
            .kit_root(KIT)
            .env("HOME", &self.dir.path("home"))
            .env("USERPROFILE", &self.dir.path("home"))
            .env("CLAUDE_KIT_TURN_STATE", &self.dir.path("state"))
            .env("CLAUDE_KIT_CACHE_DIR", &self.dir.path("cache"))
            .env("CLAUDE_KIT_DB", &self.dir.path("none.db"))
            .now_ms(now_ms());
        for name in ["PATH", "SYSTEMROOT", "PATHEXT"] {
            call = call.env(name, &std::env::var(name).unwrap_or_default());
        }
        call
    }

    pub fn call(&self) -> TestCall {
        self.call_of(json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": "s1", "cwd": self.dir.path("repo") }))
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
