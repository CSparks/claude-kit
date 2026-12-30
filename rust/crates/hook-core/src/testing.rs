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

use kit_base::local_path::walks;
use kit_base::{Clock, Env};
use serde_json::Value;

use crate::budget::Budget;
use crate::call::Call;
use crate::check::{Check, Verdict};
use crate::payload::Payload;

const TEST_TIME: Duration = Duration::from_secs(60);
const TIMED_RUNS: usize = 5;
const LONGEST_WORK: Duration = Duration::from_secs(2);
/// 2026-01-02T03:04:05.678Z
pub const TEST_NOW_MS: i64 = 1_767_323_045_678;

pub struct TestCall(Call);

impl From<Call> for TestCall {
    fn from(call: Call) -> TestCall {
        TestCall(call)
    }
}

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
        crate::readings::judged(check, &self.build())
    }

    /// Runs the check on its ordinary path and panics when it starts more programs or takes longer than `budget`. Every
    /// program counts, one for a shared fact of [`Call`] too. The best time of a few runs counts, so a busy machine
    /// fails nothing; the starts of every run do.
    ///
    /// ```
    /// # use hook_core::{testing::TestCall, Answer, Call, Check, Verdict};
    /// # use serde_json::json;
    /// # struct Quiet;
    /// # impl Check for Quiet {
    /// #     fn name(&self) -> &'static str { "quiet" }
    /// #     fn check_id(&self) -> &'static str { "quiet" }
    /// #     fn run(&self, _: &Call) -> Verdict { Ok(Answer::pass()) }
    /// # }
    /// let ls = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "ls" } });
    /// TestCall::new(ls).assert_within(&Quiet, Quiet.budget());
    /// ```
    pub fn assert_within(self, check: &dyn Check, budget: Budget) -> Verdict {
        let mut best = f64::INFINITY;
        let mut last = None;
        for _ in 0..TIMED_RUNS {
            let mut call = self.0.clone();
            call.env = call.env.for_event();
            let started = Instant::now();
            let verdict = check.run(&call);
            best = best.min(started.elapsed().as_secs_f64() * 1e3);
            let starts = call.env.starts() + call.env.shared_starts();
            assert!(starts <= budget.starts, "{} started {starts} programs, its budget is {}", check.name(), budget.starts);
            last = Some(verdict);
            if !budget.is_slow(best) {
                break;
            }
        }
        assert!(!budget.is_slow(best), "{} took {best:.1} ms at best, its budget is {} ms", check.name(), budget.ms);
        last.expect("it ran")
    }

    /// Runs the check once and gives its answer with the paths it asked the disk for ([`kit_base::local_path::walks`]). It may
    /// start no program. For a check whose time says more of the machine and of an unoptimized build than of its work: only a
    /// time no machine explains fails it, since computing and a read past the counter are seen in nothing else.
    pub fn work(self, check: &dyn Check) -> (Verdict, u32) {
        let mut call = self.0;
        call.env = call.env.for_event();
        let before = walks();
        let started = Instant::now();
        let verdict = check.run(&call);
        let took = started.elapsed();
        println!("{} took {:.0} ms", check.name(), took.as_secs_f64() * 1e3);
        assert!(took < LONGEST_WORK, "{} took {:.1} s", check.name(), took.as_secs_f64());
        let starts = call.env.starts() + call.env.shared_starts();
        assert_eq!(starts, 0, "{} started a program", check.name());
        (verdict, walks() - before)
    }
}

/// A new empty folder, removed with everything in it when the value is dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> TempDir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        // A process id comes round again, and its earlier holder may have left its folder: only a new one is taken.
        loop {
            let dir = std::env::temp_dir().join(format!("kit-{label}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            match std::fs::create_dir(&dir) {
                Ok(()) => return TempDir(dir),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("temp folder {}: {error}", dir.display()),
            }
        }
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
