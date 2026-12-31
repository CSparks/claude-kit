//! What the gate says without refusing.

use hook_dispatch_rules::capability_stale::{stale_warning, STALE_TABLE_CHECK};
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_broker::slots::collapse_repeats::{collapse_repeats, MIN_RUN};
use kit_store::dispatch::dispatch_context::{waste_warning, WASTE_CHECK};
use kit_store::tickets::agent_roster::{read_agents, AGENT_ROSTER_TAIL};
use tree_changes::turns_of;

use crate::agent_loaded::{unloaded_agent_warning, AGENT_LOADED_CHECK};
use crate::asset_brief::{asset_brief_warning, ASSET_BRIEF_CHECK};
use crate::compile_state::compile_state_warning;
use crate::facts::{Facts, Report};
use crate::handoff_due::handoff_due_line;
use crate::owed_edit::{owed_edit_warning, OWED_EDIT_CHECK};
use crate::stop_condition::stop_condition_warning;
use crate::superseded::{superseded_warnings, SUPERSEDED_CHECK};
use crate::trees;
use crate::unattended::{unattended_warning, UNATTENDED_CHECK};
use crate::writer_env::{writer_env_warning, WRITER_ENV_CHECK};

/// The warnings about the brief, noted whether or not the call is refused; those the agent is also told when it passes
/// are returned.
pub(crate) fn brief_notes(facts: &Facts, report: &mut Report) -> Vec<String> {
    if !facts.excluded(SUPERSEDED_CHECK) {
        let lines = report.asked(superseded_warnings(facts));
        if !lines.is_empty() {
            report.warn(&lines.join("\n"));
        }
    }
    let unless_excluded = |check: &str, warn: &dyn Fn() -> Option<String>| (!facts.excluded(check)).then(warn).flatten();
    let notes: Vec<String> = [
        unless_excluded(UNATTENDED_CHECK, &|| unattended_warning(facts)),
        compile_state_warning(facts),
        stop_condition_warning(facts.prompt),
        unless_excluded(WRITER_ENV_CHECK, &|| writer_env_warning(facts.prompt)),
        unless_excluded(OWED_EDIT_CHECK, &|| owed_edit_warning(facts.prompt)),
        unless_excluded(ASSET_BRIEF_CHECK, &|| asset_brief_warning(facts)),
    ]
    .into_iter()
    .flatten()
    .collect();
    notes.iter().for_each(|note| report.note(note));
    notes
}

fn registry_warning(facts: &Facts) -> Option<String> {
    if !facts.has_input || facts.excluded(AGENT_LOADED_CHECK) {
        return None;
    }
    unloaded_agent_warning(facts).map(|warning| format!("{warning}\n\n{}", facts.footer(AGENT_LOADED_CHECK)))
}

fn table_warning(facts: &Facts) -> Option<String> {
    if !facts.has_input || facts.excluded(STALE_TABLE_CHECK) {
        return None;
    }
    let call = facts.call;
    stale_warning(&turns_of(call), call.payload.session_id(), facts.root, call.clock, &call.env, &call.kit_root)
}

fn waste(facts: &Facts) -> Option<String> {
    if facts.excluded(WASTE_CHECK) {
        return None;
    }
    let rows = read_agents(facts.root, AGENT_ROSTER_TAIL, None);
    waste_warning(&rows, &facts.call.env, &|lines: &[&str]| collapse_repeats(lines, MIN_RUN))
}

/// A dispatch that goes out: the session takes the checkout, and the agent is told what the brief lacks.
pub(crate) fn on_pass(facts: &Facts, report: &mut Report, notes: &[String]) {
    trees::register_writer_dispatch(facts);
    for text in [registry_warning(facts), table_warning(facts)].into_iter().flatten() {
        report.warn(&text);
    }
    // The same text for nearly every dispatch: it would cost the session more than it tells.
    for text in [trees::worker_advice_text(facts), facts.call.env.timed("waste", || waste(facts))].into_iter().flatten() {
        report.note(&text);
    }
    // Standard error of a call let through is never shown.
    if !notes.is_empty() && !is_gate_dry_run(&facts.call.env) {
        report.context(format!(
            "{}\nThe agent starts without that line: send it to the agent now (SendMessage) and put it in the next brief.",
            notes.join("\n")
        ));
    }
    if let Some(line) = handoff_due_line(facts) {
        report.context(line);
    }
    report.say_unavailable(facts, false);
}
