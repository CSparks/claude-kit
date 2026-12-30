//! The log lines of what waited for a build, was refused or was let in beside one
//! (`kit_broker::slots::build_log`): kind `edit` for an edit of one file, kind `shell` for a shell command that rewrites a
//! tree. One line has the end and outcome, and before it one is written when a wait starts, under the same id. A command
//! whose writes cannot be told, run beside a build of its tree, leaves one `unheld` line.

use std::sync::atomic::{AtomicU64, Ordering};

use hook_core::Call;
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_broker::slots::build_log::{self, build_of};
use kit_broker::slots::iso_time::iso_string;
use serde_json::{json, Map, Value};

/// The check a failed log write is reported under.
pub const LOG_CHECK: &str = "edit-wait-log";

pub mod outcome {
    pub const LANDED: &str = "landed";
    pub const PAST_COMPILE: &str = "landed: the build is past its compile phase";
    pub const UNREACHED: &str = "landed: no module reaches the file";
    pub const TESTS_OF_DEPENDENCY: &str = "landed: the build reads the crate without its tests, and the file is one of them";
    pub const EXCLUDED:&str = "landed: the project excludes the file from this check";
    pub const AT_CAP: &str = "refused at the cap";
    pub const SAME_FILE: &str = "refused for the same file";
    pub const BATCH: &str = "refused for the batch";
    pub const STRANDS: &str = "refused: it takes away what the crate still names";
    pub const FAILED: &str = "wait failed";
    pub const STOPPED: &str = "stopped";
    pub const RAN: &str = "ran after the wait";
    /// A line that may build leaves no mark: its own build would wait for it.
    pub const RAN_UNMARKED: &str = "ran after the wait, unmarked since the line may build";
    pub const RUN_AGAIN: &str = "refused after the wait: run it again, it can discard work";
}

/// One record.
pub struct WaitLog<'a> {
    call: &'a Call,
    fields: Map<String, Value>,
    /// The first write that failed.
    failed: Option<String>,
}

pub(crate) type EditLog<'a> = WaitLog<'a>;

impl<'a> WaitLog<'a> {
    fn of(call: &'a Call, kind: &str, tree: &str, agent: &str, about: (&str, &str)) -> WaitLog<'a> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = format!("{}-{}-{}", call.clock.now_ms, std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let kit = jspath::basename(Style::native(), &call.kit_root);
        let project = jspath::basename(Style::native(), tree);
        let mut fields = Map::new();
        let written = json!({
            "kind": kind, "id": id, "start": iso_string(call.clock.now_ms), "project": project, "tree": tree,
            "session": call.payload.session_id(), "agent": agent, "kit": kit,
        });
        if let Value::Object(written) = written {
            fields = written;
        }
        fields.insert(about.0.to_string(), Value::from(about.1));
        WaitLog { call, fields, failed: None }
    }

    /// The record of an edit of `rel`.
    pub(crate) fn new(call: &'a Call, tree: &str, rel: &str, agent: &str) -> WaitLog<'a> {
        WaitLog::of(call, "edit", tree, agent, ("file", rel))
    }

    /// The record of a shell call, named by the verbs it runs: its command line may carry a secret.
    pub fn shell(call: &'a Call, tree: &str, verbs: &str, agent: &str) -> WaitLog<'a> {
        WaitLog::of(call, "shell", tree, agent, ("command", verbs))
    }

    fn write(&mut self, now_ms: i64, record: Map<String, Value>) {
        if is_gate_dry_run(&self.call.env) {
            return;
        }
        if let Err(error) = build_log::append(&self.call.env, now_ms, record) {
            self.failed.get_or_insert(error);
        }
    }

    /// Written when the wait starts, so one that never ends leaves a start alone.
    pub fn begin(&mut self, hold: &Value) {
        let mut record = self.fields.clone();
        record.insert("event".into(), Value::from("start"));
        record.insert("build".into(), build_of(hold));
        self.write(self.call.clock.now_ms, record);
    }

    /// The one line of a command that was not held beside the build of `hold`, and the error of a write that failed.
    pub fn unheld(mut self, hold: &Value) -> Option<String> {
        let mut record = std::mem::take(&mut self.fields);
        record.insert("event".into(), Value::from("unheld"));
        record.insert("build".into(), build_of(hold));
        self.write(self.call.clock.now_ms, record);
        self.failed
    }

    /// The last line, and the error of a write that failed.
    pub fn end(mut self, outcome: &str, now_ms: i64, hold: Option<&Value>, others: &[String]) -> Option<String> {
        let mut record = std::mem::take(&mut self.fields);
        record.insert("event".into(), Value::from("end"));
        record.insert("end".into(), Value::from(iso_string(now_ms)));
        record.insert("waited_ms".into(), Value::from(now_ms - self.call.clock.now_ms));
        record.insert("outcome".into(), Value::from(outcome));
        if let Some(hold) = hold {
            record.insert("build".into(), build_of(hold));
        }
        if !others.is_empty() {
            record.insert("other".into(), Value::from(others.to_vec()));
        }
        self.write(now_ms, record);
        self.failed
    }
}
