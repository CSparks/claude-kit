//! PreToolUse (`Workflow`): every `agent()` in a workflow script names its model and labels its row with a model tag
//! (hooks/workflow-gate.mjs). A workflow's agents fire no Agent PreToolUse, so the script is the only place the label can be
//! enforced. A workflow run by name has no script here and passes with a notice; an unreadable script file passes.

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_store::block_triage::triage_footer;

mod code_mask;
mod own_keys;
pub mod script_path;
pub mod workflow_lint;

use script_path::is_network_or_device;
use workflow_lint::{has_escape, lint_workflow_script, Problem};

pub const CHECK: &dyn Check = &WorkflowGate;

const SHOWN: usize = 8;
const NOT_READ: &str = "BLOCKED: Workflow scriptPath is a network or device path, which is not read, so its agent() calls cannot be checked (KIT-T461). Pass the script inline or from a local file.";
const BY_NAME: &str = "workflow-gate: workflow run by name, script not linted (KIT-T461) - every agent() in it must still pass model and a [Model] label.\n";

pub struct WorkflowGate;

impl Check for WorkflowGate {
    fn name(&self) -> &'static str {
        "workflow-gate"
    }

    fn check_id(&self) -> &'static str {
        "workflow-labels"
    }

    /// Both `script` and `scriptPath` are linted when both are given: the Workflow tool runs the file, the JavaScript
    /// reads the inline text.
    fn run(&self, call: &Call) -> Verdict {
        let input = call.payload.tool_input();
        let inline = input.get("script").and_then(|value| value.as_str());
        let path = input.get("scriptPath").and_then(|value| value.as_str());
        if inline.is_none() && path.is_none() {
            return Ok(Answer::pass().note(BY_NAME));
        }
        if let Some(refused) = inline.and_then(|script| judge(script, call)) {
            return Ok(refused);
        }
        let Some(path) = path else {
            return Ok(Answer::pass());
        };
        if is_network_or_device(path, cfg!(windows)) {
            return Ok(Answer::refuse(format!("{NOT_READ}\n{}", triage_footer(&call.transcript()))));
        }
        Ok(read_script(&call.cwd, path).and_then(|script| judge(&script, call)).unwrap_or_default())
    }
}

/// The refusal of one script, `None` when it passes.
fn judge(script: &str, call: &Call) -> Option<Answer> {
    if has_escape(script) {
        return None;
    }
    let problems = lint_workflow_script(script);
    (!problems.is_empty()).then(|| Answer::refuse(refusal(&problems, &call.transcript())))
}

/// The text of the script file, `None` when it cannot be read.
fn read_script(cwd: &str, path: &str) -> Option<String> {
    let file = jspath::resolve(Style::native(), cwd, &[path]);
    // A pipe never ends.
    if !std::fs::metadata(&file).is_ok_and(|found| found.is_file()) {
        return None;
    }
    Some(String::from_utf8_lossy(&std::fs::read(&file).ok()?).into_owned())
}

fn refusal(problems: &[Problem], transcript: &str) -> String {
    let mut lines = vec!["BLOCKED: Workflow script has unlabelled agent() calls (KIT-T461). Every row the maintainer sees must show its model.".to_string()];
    lines.extend(problems.iter().take(SHOWN).map(|found| format!("  line {}: {}", found.line, found.problem)));
    if problems.len() > SHOWN {
        lines.push(format!("  ... and {} more", problems.len() - SHOWN));
    }
    lines.push("Pass model: 'sonnet'|'opus'|'haiku'|'fable' (the capability table's family for the job) and label: '[Sonnet 5.5] what it does' on each call.".to_string());
    lines.push("Deliberate exception: put [allow-unlabelled-workflow: <reason>] in the script.".to_string());
    format!("{}\n{}", lines.join("\n"), triage_footer(transcript))
}
