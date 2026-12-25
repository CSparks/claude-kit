//! UserPromptSubmit: tells a long-lived session once per handoff that its UAT handoff is due (hooks/uat-due-notice.mjs).

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::stop::{session, turn_store};
use kit_base::paths::adopted;
use kit_store::exclusions::path_excluded;
use kit_store::questions::uat_day::{due_line, last_handoff, uat_root, UAT_CHECK};
use serde_json::{json, Value};

use crate::news;

pub struct UatDueNotice;

impl Check for UatDueNotice {
    fn name(&self) -> &'static str {
        "uat-due-notice"
    }

    fn check_id(&self) -> &'static str {
        UAT_CHECK
    }

    fn run(&self, call: &Call) -> Verdict {
        if !call.agent().is_empty() {
            return Ok(Answer::pass());
        }
        let root = uat_root(&call.root(), &call.env);
        if root.is_empty() || !adopted(&root) || path_excluded(&root, UAT_CHECK, &root) {
            return Ok(Answer::pass());
        }
        let line = due_line(&turn_store(call), &root, call.clock.now_ms);
        if line.is_empty() {
            return Ok(Answer::pass());
        }
        let handoff = last_handoff(&root).and_then(|last| last.get("at").and_then(Value::as_str).map(str::to_string)).unwrap_or_default();
        let told = json!({ "session": session(call), "handoffAt": handoff, "over": line.contains("OVERDUE") });
        Ok(if news(call, &root, "uat-due-told", &told) { Answer::pass().context(line) } else { Answer::pass() })
    }
}
