//! The text each consumer of the inbox rulings prints (hooks/lib/ruling-messages.mjs).

use super::inbox_rulings::{ruling_lines, Ruling, LINE_MAX, PROMOTE_COMMAND};
use crate::tickets::gate_tokens::RULINGS_CHECKED;

const ORIENT_SHOWN: usize = 8;
const DRAFT_SHAPE: &str = "a draft with a **Maintainer:** paragraph quoting him verbatim, a **Decision:** and a **Why:**";
const CLEAR_FALSE_MATCH: &str = "t triage <id> --skip";

pub const RULINGS_HEADER: &str = "--- UN-PROMOTED MAINTAINER RULINGS (inbox notes quoting him; promote before designing) ---";

/// The cap receipt line for a note that quotes the maintainer.
pub fn ruling_demand(id: &str) -> String {
    let promote = PROMOTE_COMMAND.replacen("<inbox id>", id, 1);
    let clear = CLEAR_FALSE_MATCH.replacen("<id>", id, 1);
    format!("RULING CAPTURED: {id} quotes the maintainer. A ruling resting in the inbox is not the record (KIT-T938). Promote it THIS turn, before other work: write {DRAFT_SHAPE}, then {promote}. The Stop hook blocks until the note leaves the inbox. Not a ruling: {clear}.")
}

/// The Stop block for rulings captured this turn; the caller appends the triage footer.
pub fn stop_block(fresh: &[Ruling]) -> String {
    let mut lines = vec![format!("BLOCKED: {} maintainer ruling(s) captured this turn still rest in the inbox (KIT-T938). The record is a decision, not a note:", fresh.len())];
    lines.extend(ruling_lines(fresh, fresh.len(), LINE_MAX));
    lines.push(format!("Promote each now: write {DRAFT_SHAPE}, then {PROMOTE_COMMAND}. A note that is not a ruling clears with {CLEAR_FALSE_MATCH}."));
    lines.join("\n")
}

/// The Stop block for directives resting in the framework inbox past `days`.
pub fn overdue_block(overdue: &[Ruling], days: u64) -> String {
    let mut lines = vec![format!("BLOCKED: {} maintainer directive(s) have rested in the framework inbox for {days}+ days without triage (KIT-T943). A framework directive left in the inbox is never built:", overdue.len())];
    lines.extend(ruling_lines(overdue, ORIENT_SHOWN, LINE_MAX));
    lines.push(format!("Triage each now: promote with {PROMOTE_COMMAND} and file the framework ticket it implies, or clear a note that is no directive with {CLEAR_FALSE_MATCH}."));
    lines.join("\n")
}

/// The Stop and PreCompact warning for rulings older than this turn.
pub fn stale_warning(old: &[Ruling]) -> String {
    let mut lines = vec![format!("WARNING: {} maintainer ruling(s) from earlier still rest in the inbox, un-promoted (KIT-T938). Later sessions design against the record, not these notes:", old.len())];
    lines.extend(ruling_lines(old, ORIENT_SHOWN, LINE_MAX));
    lines.push(format!("Promote with {PROMOTE_COMMAND}; a note that is not a ruling clears with {CLEAR_FALSE_MATCH}."));
    lines.join("\n")
}

/// The SessionStart lines, empty when nothing waits.
pub fn orient_block(rulings: &[Ruling]) -> Vec<String> {
    if rulings.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![RULINGS_HEADER.to_string()];
    lines.extend(ruling_lines(rulings, ORIENT_SHOWN, LINE_MAX));
    lines.push(format!("  Read them with q show <id> before you design: they bind. Promote: {PROMOTE_COMMAND}. Not a ruling: {CLEAR_FALSE_MATCH}."));
    lines.push(String::new());
    lines
}

/// The dispatch block for a planner that cites no inbox search; the caller appends the footer.
pub fn plan_block(rulings: &[Ruling], agent: &str, pending: usize) -> String {
    let agent = if agent.is_empty() { "(default)" } else { agent };
    let mut lines = vec![
        format!("BLOCKED: a design or plan brief goes out with {pending} un-triaged inbox note(s), {} of them quoting the maintainer, and cites no search of them (KIT-T938).", rulings.len()),
        format!("  agent: {agent}"),
    ];
    lines.extend(ruling_lines(rulings, ORIENT_SHOWN, LINE_MAX));
    if pending > rulings.len() {
        lines.push(format!("  +{} other un-triaged note(s): q inbox", pending - rulings.len()));
    }
    lines.extend([
        String::new(),
        "A ruling captured as a note and never promoted was designed against the opposite once, and the maintainer had to repeat it in capitals.".to_string(),
        format!("Read the notes (q inbox, q show <id>), build the plan on them, and promote each with {PROMOTE_COMMAND}."),
        String::new(),
        format!("Fix: add {}, or [rulings-checked: none apply: <why>] to the prompt.", RULINGS_CHECKED.form),
    ]);
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demand_names_the_note_and_an_empty_list_prints_nothing() {
        let demand = ruling_demand("2026-01-01-x");
        assert!(demand.contains("t decide --file <draft.md> --from 2026-01-01-x. The Stop hook"));
        assert!(demand.ends_with("t triage 2026-01-01-x --skip."));
        assert!(orient_block(&[]).is_empty());
    }
}
