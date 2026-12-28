//! The log lines of an edit that waited, was refused or was let in beside a build of its crate
//! (`kit_broker::slots::build_log`, kind `edit`): one with its end and outcome, and before it one when a wait starts, under
//! the same id.

use std::sync::atomic::{AtomicU64, Ordering};

use hook_core::Call;
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_broker::slots::build_log;
use kit_broker::slots::iso_time::iso_string;
use serde_json::{json, Map, Value};

/// The check a failed log write is reported under.
pub(crate) const LOG_CHECK: &str = "edit-wait-log";

pub(crate) mod outcome {
    pub const LANDED: &str = "landed";
    pub const PAST_COMPILE: &str = "landed: the build is past its compile phase";
    pub const UNREACHED: &str = "landed: no module reaches the file";
    pub const EXCLUDED: &str = "landed: the project excludes the file from this check";
    pub const AT_CAP: &str = "refused at the cap";
    pub const SAME_FILE: &str = "refused for the same file";
    pub const BATCH: &str = "refused for the batch";
    pub const FAILED: &str = "wait failed";
    pub const STOPPED: &str = "stopped";
}

/// One edit's record.
pub(crate) struct EditLog<'a> {
    call: &'a Call,
    fields: Map<String, Value>,
    /// The first write that failed.
    failed: Option<String>,
}

fn build_of(hold: &Value) -> Value {
    let of = |key: &str| hold.get(key).cloned().unwrap_or(Value::Null);
    json!({ "pid": of("pid"), "command": of("label"), "cwd": of("cwd"), "started": of("ts"), "by": of("by"), "writer": of("writer"), "record": of("name") })
}

impl<'a> EditLog<'a> {
    pub fn new(call: &'a Call, tree: &str, rel: &str, agent: &str) -> EditLog<'a> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = format!("{}-{}-{}", call.clock.now_ms, std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let kit = jspath::basename(Style::native(), &call.kit_root);
        let project = jspath::basename(Style::native(), tree);
        let fields = json!({
            "kind": "edit", "id": id, "start": iso_string(call.clock.now_ms), "project": project, "tree": tree,
            "session": call.payload.session_id(), "agent": agent, "file": rel, "kit": kit,
        });
        let Value::Object(fields) = fields else { unreachable!("an object was written") };
        EditLog { call, fields, failed: None }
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
