//! PreToolUse on a delegation (hooks/dispatch-label.mjs): the call carries the model the capability table gives its job
//! and a description that starts with that model's tag. The call is never rewritten: the refusal names each field to
//! change and its exact value. It applies in every repo. It matters to Task and Agent calls only.

use hook_core::{Answer, Call, Check, Verdict};
use hook_dispatch_rules::dispatch_label::{label_block_text, label_problems, LABEL_CHECK};
use hook_dispatch_rules::Dispatch;
use kit_store::block_triage::triage_footer;
use serde_json::Value;

pub const CHECK: &dyn Check = &DispatchLabel;

const EVERY_REQUIREMENT: &str = "Every requirement of a dispatch, before you resend: q gates agent\n";

pub struct DispatchLabel;

impl Check for DispatchLabel {
    fn name(&self) -> &'static str {
        "dispatch-label"
    }

    fn check_id(&self) -> &'static str {
        "label"
    }

    fn run(&self, call: &Call) -> Verdict {
        let Some(input) = call.payload.get("tool_input").filter(|input| input.is_object() || input.is_array()) else {
            return Ok(Answer::pass());
        };
        let root = call.root();
        let text = |key: &str| input.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
        let prompt = text("prompt").or_else(|| text("message")).unwrap_or("");
        let dispatch = Dispatch { root: &root, input, prompt, env: &call.env, kit_root: &call.kit_root };
        // A table that cannot be read refuses (hook-dispatch-rules, DIFFERENCES.md).
        let problems = match label_problems(&dispatch, call.payload.value()) {
            Ok(problems) => problems,
            Err(error) => {
                return Ok(Answer::refuse(format!(
                    "BLOCKED: the delegation's model could not be checked ({LABEL_CHECK}): the capability table cannot be read ({error}).\n"
                )))
            }
        };
        if problems.is_empty() {
            return Ok(Answer::pass());
        }
        let footer = triage_footer(&call.transcript());
        Ok(Answer::refuse(format!("{}{EVERY_REQUIREMENT}{footer}", label_block_text(&problems))))
    }
}
