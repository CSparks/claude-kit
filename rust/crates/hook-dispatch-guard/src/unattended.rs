//! `dispatch-unattended` (hooks/dispatch-unattended.mjs): a brief into a rapid-game repo that orders a windowed game run
//! without naming RG_UNATTENDED is told to add it. A warning.

use regex::Regex;

use crate::facts::Facts;
use crate::text::{pattern, tail16};

pub(crate) const UNATTENDED_CHECK: &str = "dispatch-unattended";
const FRAMEWORK_NAME: &str = "rapid-game";
const ENV_NAME: &str = "RG_UNATTENDED";
const NEGATION_REACH: usize = 60;
const RUNS_SHOWN: usize = 3;

fn game_runs() -> [&'static Regex; 5] {
    [
        pattern!(r"(?i)(?-u:\b)launch[- ]checks?(?-u:\b)"),
        pattern!(r"(?i)(?-u:\b)probe[- ]flights?(?-u:\b)"),
        pattern!(r"(?i)(?-u:\b)screenshot[- ]captures?(?-u:\b)|(?-u:\b)capture (?:the )?screenshots?(?-u:\b)"),
        pattern!(r"(?i)(?-u:\b)asset[_-]shots?(?-u:\b)|(?-u:\b)owner[_-]shots?(?-u:\b)"),
        pattern!(r"(?i)(?-u:\b)(?:start|run|launch)[{S}]+the[{S}]+(?:game|demo)(?-u:\b)"),
    ]
}

/// A clause that forbids the run orders nothing.
fn ordered(text: &str, start: usize) -> bool {
    let clause = text[..start].rsplit(['.', ';', '\n']).next().unwrap_or("");
    !pattern!(r"(?i)(?-u:\b)(?:never|don'?t|do not|must not|cannot|can'?t|not|no|without|avoid|skip|instead of)(?-u:\b)")
        .is_match(tail16(clause, NEGATION_REACH))
}

fn game_run_orders(text: &str) -> Vec<String> {
    let mut orders: Vec<String> = Vec::new();
    for pattern in game_runs() {
        for found in pattern.find_iter(text).filter(|found| ordered(text, found.start())) {
            let order = found.as_str().to_lowercase();
            if !orders.contains(&order) {
                orders.push(order);
            }
        }
    }
    orders
}

pub(crate) fn unattended_warning(facts: &Facts) -> Option<String> {
    if facts.prompt.contains(ENV_NAME) {
        return None;
    }
    let runs = game_run_orders(facts.prompt);
    if runs.is_empty() || !facts.dispatch.frameworks(facts.target()).iter().any(|f| f.name.as_deref() == Some(FRAMEWORK_NAME)) {
        return None;
    }
    let shown: Vec<String> = runs.iter().take(RUNS_SHOWN).map(|run| format!("\"{run}\"")).collect();
    Some(format!(
        "NOTE: this brief orders a game run ({}) without naming {ENV_NAME} (KIT-T1492): a run without {ENV_NAME}=1 locks the cursor and takes focus on the maintainer's desktop. Add \"set {ENV_NAME}=1 on every game run\".",
        shown.join(", ")
    ))
}
