//! PreToolUse ExitPlanMode (hooks/plan-exit-gate.mjs): a plan leaves plan mode only with its framework citation.

use hook_core::{Answer, Call, Check, Verdict};
use hook_dispatch_rules::dispatch_framework::{framework_first_block, FRAMEWORK_CHECK};
use kit_base::jstext;
use kit_store::exclusions::exclude_footer;
use serde_json::Value;

pub const CHECK: &dyn Check = &PlanExitGate;

pub struct PlanExitGate;

impl Check for PlanExitGate {
    fn name(&self) -> &'static str {
        "plan-exit-gate"
    }

    fn check_id(&self) -> &'static str {
        FRAMEWORK_CHECK
    }

    fn run(&self, call: &Call) -> Verdict {
        let plan = call.payload.tool_input().get("plan").and_then(Value::as_str).unwrap_or("");
        if jstext::trim(plan).is_empty() || !call.adopted() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        if call.excluded(FRAMEWORK_CHECK, &root) {
            return Ok(Answer::pass());
        }
        let footer = exclude_footer(FRAMEWORK_CHECK, &call.transcript());
        let Some(block) = framework_first_block(&root, "plan", plan, &footer, &[], &call.kit_root) else { return Ok(Answer::pass()) };
        Ok(Answer::refuse(format!("{block}\n\nEvery requirement and tag form of a plan exit, before you resend: q gates plan\n")))
    }
}
