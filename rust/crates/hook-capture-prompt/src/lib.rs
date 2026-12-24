//! UserPromptSubmit (hooks/capture-prompt.mjs): the prompt of an adopted repo is kept in turn state, in the slot
//! `request-capture`, where request-gate reads it. It says nothing and refuses nothing.

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::{jstext, paths};
use kit_store::turn_state::{state_dir, TurnStore};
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
            let uid = user_id();
            let turns = TurnStore { dir: state_dir(&call.env, uid), uid, dry_run: is_gate_dry_run(&call.env) };
            turns.write(&root, &json!({ "prompt": prompt, "ts": call.clock.now_ms }), SLOT);
        }
        Ok(Answer::pass())
    }
}

#[cfg(unix)]
fn user_id() -> Option<u32> {
    // SAFETY: getuid takes nothing and cannot fail.
    Some(unsafe { libc::getuid() })
}

#[cfg(not(unix))]
fn user_id() -> Option<u32> {
    None
}
