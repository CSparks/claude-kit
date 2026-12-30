//! PreToolUse on a delegation (hooks/dispatch-guard.mjs): every check of a dispatch at the one place its cost is
//! decided. All findings of one call are reported together, in the JavaScript's order. It matters to Task and Agent
//! calls in an adopted repo and leaves first otherwise.
//!
//! A check that cannot read what it needs passes and says so; the others still count.
//!
//! The launch of a tagged writer or of a reader starts no program. git is started only on these paths, none of them
//! ordinary: a build or fix brief with no `[prior-work-checked:]` tag (untracked files and stashes have no file read), a
//! brief that orders a test run or a brokered checkout (which files are tracked), a `plugin:agent` type whose definition
//! changed after the session started (when it was added), another session's claim on a declared file, and a roster agent
//! that died without a stop. A checkout with a `broker:` section has the machine measured, once, by the broker's reader.

mod advice;
mod agent_loaded;
mod asset_brief;
mod compile_state;
mod facts;
mod handoff_due;
mod model_checks;
mod owed_edit;
mod refusals;
mod shared_tree;
mod stop_condition;
mod superseded;
mod text;
mod trees;
mod unattended;
mod writer_env;

use hook_core::{Answer, Call, Check, Verdict};
use hook_dispatch_rules::refused_draft::{draft_line, save_refused_draft};
use serde_json::{Map, Value};

pub use compile_state::COMPILE_STATE_CHECK;
use facts::{Facts, Report};
pub use unattended::UNATTENDED_CHECK;

pub const CHECK: &dyn Check = &DispatchGuard;

pub struct DispatchGuard;

impl Check for DispatchGuard {
    fn name(&self) -> &'static str {
        "dispatch-guard"
    }

    fn check_id(&self) -> &'static str {
        "brief"
    }

    fn run(&self, call: &Call) -> Verdict {
        if !call.adopted() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        let empty = Value::Object(Map::new());
        let given = call.payload.get("tool_input").filter(|v| !v.is_null());
        let input = given.unwrap_or(&empty);
        let field = |key: &str| input.get(key).and_then(Value::as_str).filter(|t| !t.is_empty());
        let prompt = field("prompt").or_else(|| field("message")).unwrap_or("");
        let facts = Facts::new(call, &root, input, given.is_some(), prompt);
        let mut report = Report::default();

        let blocks = refusals::all(&facts, &mut report);
        let notes = advice::brief_notes(&facts, &mut report);
        if blocks.is_empty() {
            advice::on_pass(&facts, &mut report, &notes);
            return Ok(report.answer(None));
        }
        let queued = (blocks.len() == 1).then(|| trees::queue_behind_overlap(&facts)).flatten();
        let label = model_checks::label_check(&facts, &mut report);
        let draft = save_refused_draft("agent", &draft(input, prompt), call.payload.text("tool_use_id"), call.clock.now_ms, &call.env);
        let mut lines = blocks;
        lines.extend(label);
        lines.extend(queued);
        lines.push(format!(
            "{} It lists every failing check and a SKELETON of the tags each needs; every requirement and tag form: q gates agent",
            draft_line("agent", &draft)
        ));
        Ok(report.answer(Some(format!("{}\n", lines.join("\n")))))
    }
}

/// The call as `q gates agent --draft` reads it; an absent field stays absent.
fn draft(input: &Value, prompt: &str) -> Value {
    let mut draft = Map::new();
    let mut keep = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            draft.insert(key.to_string(), value);
        }
    };
    keep("description", input.get("description").cloned());
    keep("prompt", Some(Value::from(prompt)));
    keep("model", input.get("model").cloned());
    keep("subagent_type", input.get("subagent_type").cloned());
    Value::Object(draft)
}
