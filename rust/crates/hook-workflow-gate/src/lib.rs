//! PreToolUse (`Workflow`): every `agent()` in a workflow script names its model and labels its row with a model tag
//! (hooks/workflow-gate.mjs). A workflow's agents fire no Agent PreToolUse, so the script is the only place the label can be
//! enforced. A workflow run by name has no script here and passes with a notice; an unreadable script file passes.

use std::borrow::Cow;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_store::block_triage::triage_footer;

mod code_mask;
pub mod workflow_lint;

use workflow_lint::{has_escape, lint_workflow_script, Problem};

pub const CHECK: &dyn Check = &WorkflowGate;

const SHOWN: usize = 8;
const BY_NAME: &str = "workflow-gate: workflow run by name, script not linted (KIT-T461) - every agent() in it must still pass model and a [Model] label.\n";

pub struct WorkflowGate;

impl Check for WorkflowGate {
    fn name(&self) -> &'static str {
        "workflow-gate"
    }

    fn check_id(&self) -> &'static str {
        "workflow-labels"
    }

    fn run(&self, call: &Call) -> Verdict {
        let script = match script_source(call) {
            Source::Text(script) => script,
            Source::Unreadable => return Ok(Answer::pass()),
            Source::Named => return Ok(Answer::pass().note(BY_NAME)),
        };
        if has_escape(&script) {
            return Ok(Answer::pass());
        }
        let problems = lint_workflow_script(&script);
        if problems.is_empty() {
            return Ok(Answer::pass());
        }
        Ok(Answer::refuse(refusal(&problems, &call.transcript())))
    }
}

enum Source<'a> {
    Text(Cow<'a, str>),
    Unreadable,
    Named,
}

/// Inline `script`, else the file at `scriptPath`.
fn script_source(call: &Call) -> Source<'_> {
    let input = call.payload.tool_input();
    if let Some(script) = input.get("script").and_then(|value| value.as_str()) {
        return Source::Text(Cow::Borrowed(script));
    }
    let Some(path) = input.get("scriptPath").and_then(|value| value.as_str()) else {
        return Source::Named;
    };
    let file = jspath::resolve(Style::native(), &call.cwd, &[path]);
    // A device or pipe never ends, and nothing stops a running check.
    if !std::fs::metadata(&file).is_ok_and(|found| found.is_file()) {
        return Source::Unreadable;
    }
    match std::fs::read(&file) {
        Ok(bytes) => Source::Text(Cow::Owned(String::from_utf8_lossy(&bytes).into_owned())),
        Err(_) => Source::Unreadable,
    }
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
