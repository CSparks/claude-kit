//! UserPromptSubmit (hooks/capture-prompt.mjs): the prompt of an adopted repo is kept in turn state, in the slot
//! `request-capture`, where request-gate reads it. It says nothing and refuses nothing.

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::{jstext, paths};
use kit_store::turn_state::TurnStore;
use serde_json::json;

pub const CHECK: &dyn Check = &CapturePrompt;

const SLOT: &str = "request-capture";

pub struct CapturePrompt;

impl Check for CapturePrompt {
    fn name(&self) -> &'static str {
        "capture-prompt"
    }

    fn check_id(&self) -> &'static str {
        SLOT
    }

    fn run(&self, call: &Call) -> Verdict {
        let prompt = call.payload.prompt();
        if jstext::trim(prompt).is_empty() {
            return Ok(Answer::pass());
        }
        let root = paths::git_root(call.work_dir(), &call.env);
        if paths::adopted(&root) {
            TurnStore::of(&call.env).write(&root, &json!({ "prompt": prompt, "ts": call.clock.now_ms }), SLOT);
        }
        Ok(Answer::pass())
    }
}
