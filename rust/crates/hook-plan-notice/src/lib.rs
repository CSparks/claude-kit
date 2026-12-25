//! PostToolUse (Write|Edit): the first time a session writes a plan under `~/.claude/plans/` in a repo whose framework
//! has a crate index, it is told what ExitPlanMode will ask of the plan (hooks/plan-notice.mjs). It matters only for a
//! file under that folder and leaves first otherwise. Never refuses.

use hook_core::{Answer, Call, Check, Verdict};
use hook_dispatch_rules::dispatch_framework::{crate_indexed_frameworks, FRAMEWORK_CHECK};
use hook_dispatch_rules::gate_protocol::{gate_text, Protocol};
use kit_base::jspath::{self, Style};
use kit_base::paths;
use kit_store::exclusions::path_excluded;
use serde_json::{json, Value};
use tree_changes::turns_of;

pub const CHECK: &dyn Check = &PlanNotice;

const GATE: &str = "plan";
const SLOT_PREFIX: &str = "plan-notice-";

pub struct PlanNotice;

impl Check for PlanNotice {
    fn name(&self) -> &'static str {
        "plan-notice"
    }

    fn check_id(&self) -> &'static str {
        FRAMEWORK_CHECK
    }

    fn run(&self, call: &Call) -> Verdict {
        let input = call.payload.tool_input();
        let file = ["file_path", "path"].iter().find_map(|key| input.get(*key).and_then(Value::as_str).filter(|f| !f.is_empty())).unwrap_or("");
        if !under_plans(call, file) {
            return Ok(Answer::pass());
        }
        let root = paths::git_root(&call.cwd, &call.env);
        if !paths::adopted(&root) || path_excluded(&root, FRAMEWORK_CHECK, &root) || crate_indexed_frameworks(&root, &call.kit_root).is_empty() {
            return Ok(Answer::pass());
        }
        let session = match call.payload.session_id() {
            "" => "nosession",
            id => id,
        };
        let safe: String = session.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        let slot = format!("{SLOT_PREFIX}{safe}");
        let turns = turns_of(call);
        if turns.read(&root, &slot).is_some() {
            return Ok(Answer::pass());
        }
        turns.write(&root, &json!({ "told": true }), &slot);
        let protocol = Protocol { env: &call.env, kit_root: &call.kit_root, clock: call.clock };
        let printed = gate_text(&protocol, GATE, Some(&root))?.unwrap_or_default();
        Ok(Answer::pass().context(format!(
            "PLAN NOTICE (advisory): this repo uses a framework with a crate index. ExitPlanMode refuses a plan that does not cite the crates it read; put the tag in the plan now.\n{printed}"
        )))
    }
}

fn under_plans(call: &Call, file: &str) -> bool {
    if file.is_empty() {
        return false;
    }
    let style = Style::native();
    let plans = jspath::resolve(style, &call.cwd, &[&call.env.home_dir(), ".claude", "plans"]);
    let rel = jspath::relative(style, &plans, &jspath::resolve(style, &call.cwd, &[file]));
    !rel.is_empty() && !rel.starts_with("..") && !jspath::is_absolute(style, &rel)
}
