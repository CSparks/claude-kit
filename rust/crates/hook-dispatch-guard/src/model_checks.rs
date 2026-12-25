//! The checks of the model a delegation runs on: an inherited fable, a model that cannot be named, the canonical label.

use hook_dispatch_rules::dispatch_label::{label_block_text, label_problems, LABEL_CHECK};
use hook_dispatch_rules::gate_protocol::LADDER_CHECK;
use kit_store::dispatch::gate_jobs::read_ladder;
use kit_store::tickets::gate_tokens::ALLOW_FABLE;
use kit_store::tickets::model_tag::{is_known_model, latest_assistant_model};
use serde_json::Value;

use crate::facts::{Facts, Report};
use crate::refusals::{open, transcript};

/// The silent inherit: no model on the call in a fable session.
pub(crate) fn ladder_block(facts: &Facts) -> Option<String> {
    if facts.excluded(LADDER_CHECK) {
        return None;
    }
    let allowed = facts.call.env.get("CLAUDE_KIT_ALLOW_FABLE").unwrap_or("").to_ascii_lowercase();
    if ALLOW_FABLE.is_in(facts.prompt) || ["1", "true", "yes"].contains(&allowed.as_str()) || has_model(facts) {
        return None;
    }
    let parent = latest_assistant_model(transcript(facts));
    if !parent.to_ascii_lowercase().contains("fable") {
        return None;
    }
    Some(
        [
            "BLOCKED: this delegation would run on fable — the plan fallback, explicit-only otherwise.".to_string(),
            format!("  agent: {}   cause: no model on the call — inherits the fable session ({parent})", facts.label),
            String::new(),
            "The kit capability table (.ai/config.yml dispatch.jobs, KIT-D080) picks a family per job:".to_string(),
            "coordination, fixes and refactors -> sonnet; plans, big builds, design, assets -> opus; trivial chores -> haiku;".to_string(),
            "fable is the plan fallback + explicit-only work — and must be CHOSEN, never inherited.".to_string(),
            "Kit agents carry no model; the call must name one.".to_string(),
            String::new(),
            "Fix: pass an explicit model on the Agent call — model:'sonnet', 'opus' or 'haiku' (resolve".to_string(),
            "with: node <kit>/scripts/dispatch-ladder.mjs resolve --job <job>), or model:'fable' if".to_string(),
            "this genuinely needs the top family.".to_string(),
            "To keep a model-less fable inherit: include [allow-fable: <reason>] in the prompt.".to_string(),
            String::new(),
            facts.footer(LADDER_CHECK),
        ]
        .join("\n"),
    )
}

fn has_model(facts: &Facts) -> bool {
    facts.input.get("model").is_some_and(|m| !m.is_null() && m.as_str() != Some("") && *m != Value::Bool(false))
}

/// A dispatch whose model cannot be named would be listed unlabelled, so it never starts.
pub(crate) fn unlabelled_block(facts: &Facts) -> Option<String> {
    if !open(facts, LADDER_CHECK) {
        return None;
    }
    let definitions = facts.dispatch.definitions();
    let model = definitions.row_model(facts.root, facts.input, facts.call.payload.value());
    // The table is parsed only for a name the harness families do not settle.
    if !model.is_empty() && (is_known_model(&model, None) || is_known_model(&model, read_ladder(&definitions).ok().as_ref())) {
        return None;
    }
    let cause = if model.is_empty() { "no model on the call and none resolvable from the session".to_string() } else { format!("unknown model \"{model}\"") };
    Some(
        [
            "BLOCKED: this delegation cannot be labelled with a model (KIT-T403).".to_string(),
            format!("  agent: {}   cause: {cause}", facts.label),
            String::new(),
            "Every agent listing prints [model] first; a dispatch with no resolvable model is refused.".to_string(),
            "Fix: pass an explicit model on the Agent call — model:'sonnet', 'opus', 'haiku' or 'fable'".to_string(),
            "(resolve with: node <kit>/scripts/dispatch-ladder.mjs resolve --job <job>), or include".to_string(),
            "[allow-fable: <reason>] in the prompt for a deliberate model-less fable inherit.".to_string(),
            String::new(),
            facts.footer(LADDER_CHECK),
        ]
        .join("\n"),
    )
}

/// Asked only of a call already refused.
pub(crate) fn label_check(facts: &Facts, report: &mut Report) -> Option<String> {
    if !facts.has_input {
        return None;
    }
    let problems = report.read(LABEL_CHECK, label_problems(&facts.dispatch, facts.call.payload.value()));
    (!problems.is_empty()).then(|| label_block_text(&problems))
}
