//! Runs one check on a made-up event, for the tests of a ported hook.
//!
//! ```
//! use hook_core::testing::TestCall;
//! use serde_json::json;
//! let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "ls" } }))
//!     .cwd("/repo")
//!     .env("CLAUDE_HOME", "/tmp/home")
//!     .build();
//! assert_eq!(call.payload.command(), "ls");
//! ```
//!
//! The environment starts empty and the clock stands still, so a test that reaches the real home folder or the real time
//! has to ask for it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use kit_base::{Clock, Env};
use serde_json::Value;

use crate::call::Call;
use crate::check::{Check, Verdict};
use crate::payload::Payload;

const TEST_TIME: Duration = Duration::from_secs(60);
/// 2026-01-02T03:04:05.678Z
pub const TEST_NOW_MS: i64 = 1_767_323_045_678;

pub struct TestCall(Call);

impl TestCall {
    /// Panics on a payload with no `hook_event_name` the kit answers.
    pub fn new(payload: Value) -> TestCall {
        let payload = Payload::from_value(payload).expect("a test payload names its event");
        let cwd = payload.cwd().to_string();
        TestCall(Call {
            payload,
            env: Env::default(),
            clock: Clock::fixed(TEST_NOW_MS, 0),
            cwd,
            command_dir: String::new(),
            kit_root: String::new(),
            deadline: Instant::now() + TEST_TIME,
        })
    }

    pub fn env(mut self, name: &str, value: &str) -> TestCall {
        self.0.env.set(name, value);
        self
    }

    pub fn cwd(mut self, dir: &str) -> TestCall {
        self.0.cwd = dir.to_string();
        self
    }

    pub fn kit_root(mut self, dir: &str) -> TestCall {
        self.0.kit_root = dir.to_string();
        self
    }

    pub fn now_ms(mut self, now_ms: i64) -> TestCall {
        self.0.clock.now_ms = now_ms;
        self
    }

    pub fn build(self) -> Call {
        self.0
    }

    pub fn run(self, check: &dyn Check) -> Verdict {
        check.run(&self.build())
    }
}

/// A new empty folder, removed with everything in it when the value is dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> TempDir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("kit-{label}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).expect("the temp folder is writable");
        TempDir(dir)
    }

    pub fn path(&self, below: &str) -> String {
        self.0.join(below).to_string_lossy().into_owned()
    }

    /// Writes a file, its folders included, and gives its path.
    pub fn write(&self, below: &str, text: &str) -> String {
        let file = self.0.join(below);
        std::fs::create_dir_all(file.parent().expect("a file has a folder")).expect("the temp folder is writable");
        std::fs::write(&file, text).expect("the temp folder is writable");
        file.to_string_lossy().into_owned()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
