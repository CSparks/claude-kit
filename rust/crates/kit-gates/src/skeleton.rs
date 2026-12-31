//! The lines a refused brief needs: per failing check the tag that clears it, per warning the sentence it asks for. The
//! forms are those the checks match, so what is printed is what passes. A check no tag clears is named by its own message.

use std::sync::LazyLock;

use hook_dispatch_guard::{COMPILE_STATE_CHECK, UNATTENDED_CHECK};
use hook_dispatch_rules::dispatch_brief::BRIEF_CHECK;
use hook_dispatch_rules::dispatch_conformance::CONFORMANCE_CHECK;
use hook_dispatch_rules::dispatch_difficulty::DIFFICULTY_CHECK;
use hook_dispatch_rules::dispatch_escalation::ESCALATION_CHECK;
use hook_dispatch_rules::dispatch_fixed_look::FIXED_LOOK_CHECK;
use hook_dispatch_rules::dispatch_framework::FRAMEWORK_CHECK;
use hook_dispatch_rules::dispatch_holder::HOLDER_CHECK;
use hook_dispatch_rules::dispatch_lessons::LESSONS_CHECK;
use hook_dispatch_rules::dispatch_prior_work::PRIOR_WORK_CHECK;
use hook_dispatch_rules::dispatch_rulings::RULINGS_CHECK;
use hook_dispatch_rules::dispatch_seeds::{MIN_SEEDS, SEEDS_CHECK};
use hook_dispatch_rules::dispatch_tests::TESTS_CHECK;
use hook_dispatch_rules::dispatch_tree_project::TREE_PROJECT_CHECK;
use hook_dispatch_rules::dispatch_ui::UI_CHECK;
use hook_dispatch_rules::dispatch_worker::WORKER_CHECK;
use hook_dispatch_rules::dispatch_worldgen::MACHINES_FORM;
use hook_dispatch_rules::gate_protocol::SHARED_TREE_CHECK;
use kit_store::dispatch::dispatch_context::HANDOFF_CHECK;
use kit_store::dispatch::dispatch_job::JOB_CHECK;
use kit_store::tickets::gate_tokens as tokens;
use regex::Regex;

const HEADING: &str = "SKELETON: add these to the prompt, one line per failing check (fill each <...>; read what a tag claims before writing it):";

/// What clears a check, its forms two spaces apart; None for a check no tag clears.
fn cleared_by(check: &str) -> Option<String> {
    let line = match check {
        JOB_CHECK => tokens::JOB.form.to_string(),
        ESCALATION_CHECK => tokens::ESCALATE.form.to_string(),
        SHARED_TREE_CHECK => format!("{}  or {} for an agent that writes no repo file, or {} for another checkout", tokens::PATHS.form, tokens::READ_ONLY.form, tokens::TREE.form),
        WORKER_CHECK => tokens::PATHS.form.to_string(),
        HOLDER_CHECK => format!("{} that avoid the files the message names", tokens::PATHS.form),
        TREE_PROJECT_CHECK => format!("cite a ticket of that project  or {}", tokens::MAINTAINER_TREE.form),
        LESSONS_CHECK => tokens::LESSONS_CHECKED.form.to_string(),
        CONFORMANCE_CHECK => format!("name the framework conformance test  or {}", tokens::CONFORMANCE_NOT_AFFECTED.form),
        UI_CHECK => tokens::UI_FRAMEWORK_CHECKED.form.to_string(),
        SEEDS_CHECK => format!("name at least {MIN_SEEDS} seeds or their spread, e.g. \"critique on seeds 0-11\"  or {}", tokens::NOT_PROCEDURAL.form),
        TESTS_CHECK => format!("{} naming cargo check  or {}  or, in a repo that uses rapid-game, {}", tokens::TESTS_NONE.form, tokens::TESTS.form, tokens::TESTS_SIGNOFF.form),
        BRIEF_CHECK => format!("{}  {}", tokens::MAINTAINER_WORDS.form, tokens::REUSES.form),
        PRIOR_WORK_CHECK => tokens::PRIOR_WORK_CHECKED.form.to_string(),
        RULINGS_CHECK => tokens::RULINGS_CHECKED.form.to_string(),
        FRAMEWORK_CHECK => format!("{}  with {MACHINES_FORM}", tokens::FRAMEWORK_CHECKED.form),
        FIXED_LOOK_CHECK => "name each decision the message lists, what look it fixes, and that the agent keeps it".to_string(),
        HANDOFF_CHECK => format!("resume the flagged agent once with [write-handoff] first  or {}", tokens::HANDOFF_WAIVED.form),
        _ => return None,
    };
    Some(line)
}

/// A warning names no check: each is known by words its own text holds.
const WARNINGS: [(&str, &str, &str); 2] = [
    (COMPILE_STATE_CHECK, "compile state", "End the turn with the crates you edited compiling (cargo check them)."),
    (UNATTENDED_CHECK, "rg_unattended", "Set RG_UNATTENDED=1 on every game run."),
];

/// The checks a text names in its exclusion footers, each once, in order.
fn checks_in(text: &str) -> Vec<&str> {
    static FOOTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"To exclude from this check \(id: ([\w-]+)\)").expect("a fixed pattern"));
    let mut found: Vec<&str> = Vec::new();
    for id in FOOTER.captures_iter(text).filter_map(|footer| footer.get(1)).map(|id| id.as_str()) {
        if !found.contains(&id) {
            found.push(id);
        }
    }
    found
}

/// `texts` are what the checks said of the brief, `tag` the difficulty tag its scores give.
pub fn skeleton_lines(texts: &[&str], tag: &str) -> Vec<String> {
    let said = texts.join("\n");
    let difficulty = if tag.is_empty() { tokens::DIFFICULTY.form } else { tag };
    let cleared = |check: &&str| match *check {
        DIFFICULTY_CHECK => Some(difficulty.to_string()),
        check => cleared_by(check),
    };
    let mut rows: Vec<String> = checks_in(&said).iter().filter_map(|check| Some(format!("  {check}: {}", cleared(check)?))).collect();
    let lower = said.to_lowercase();
    rows.extend(WARNINGS.iter().filter(|(_, words, _)| lower.contains(words)).map(|(check, _, line)| format!("  {check}: {line}")));
    if !rows.is_empty() {
        rows.insert(0, HEADING.to_string());
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_failing_check_gets_its_line_once() {
        let footer = |id: &str| format!("To exclude from this check (id: {id}) add one");
        let said = [footer(TESTS_CHECK), footer("dispatch-ladder"), footer(DIFFICULTY_CHECK), footer(TESTS_CHECK), "no word on the compile state".to_string()];
        let lines = skeleton_lines(&said.iter().map(String::as_str).collect::<Vec<_>>(), "[difficulty: medium]");
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines[1].starts_with("  tests-not-implicit: [tests: none] naming cargo check  or [tests: troubleshoot"));
        assert_eq!(lines[2], "  dispatch-difficulty: [difficulty: medium]");
        assert!(lines[3].starts_with("  dispatch-compile-state: End the turn"));
        assert!(skeleton_lines(&["nothing"], "").is_empty());
    }
}
