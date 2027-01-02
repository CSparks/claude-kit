//! SubagentStart: every subagent of an adopted repo gets the rules of its kind unless its definition carries them, the
//! blocks-hit report rule, its build line and the shell forms the gates refuse. Never a refusal; rules that cannot be
//! read fail the check, so no partial context is handed out.

mod build_line;

use hook_core::{Answer, Call, Check, Verdict};
use hook_session_rules::blocks_hit::BLOCKS_HIT_RULE;
use kit_base::paths;
use kit_store::agent_gate_guide::gate_guide;
use kit_store::rules::render::start_lines;
use kit_store::rules::Register;
use kit_store::tickets::model_tag::Definitions;
use kit_store::tool_writes::writer_id;

pub const CHECK: &dyn Check = &SubagentGateGuide;

pub struct SubagentGateGuide;

impl Check for SubagentGateGuide {
    fn name(&self) -> &'static str {
        "subagent-gate-guide"
    }

    fn check_id(&self) -> &'static str {
        "gate-guide"
    }

    fn run(&self, call: &Call) -> Verdict {
        let from = match call.payload.cwd() {
            "" => call.work_dir(),
            named => named,
        };
        let root = paths::git_root(from, &call.env);
        if !paths::adopted(&root) {
            return Ok(Answer::pass());
        }
        let definitions = Definitions { env: &call.env, kit_root: &call.kit_root };
        let mut lines = start_lines(&Register::read(&call.kit_root)?, &definitions, &root, call.payload.agent_type());
        lines.push(BLOCKS_HIT_RULE.to_string());
        let writer = writer_id(call.payload.session_id(), &call.agent());
        let build = build_line::build_line(call, &root, &writer);
        if !build.is_empty() {
            lines.push(build);
        }
        lines.extend(gate_guide());
        Ok(Answer::pass().context(lines.join("\n")))
    }
}
