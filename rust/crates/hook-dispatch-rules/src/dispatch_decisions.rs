//! The `brief-decisions` check of the dispatch gate (hooks/dispatch-decisions.mjs).

use kit_store::cache::Unavailable;
use kit_store::tickets::gate_tokens::RULINGS_CHECKED;

use crate::brief_grounding::{brief_decision_misses, DecisionMiss};
use crate::context::Dispatch;
use crate::dispatch_rulings::{is_design_dispatch, type_name};
use crate::js::{head16, re};

pub const DECISIONS_CHECK: &str = "brief-decisions";
const ALWAYS_GROUNDED_TYPES: [&str; 2] = ["analyst-max", "perf-tuner"];
const MAX_TITLE_SHOWN: usize = 100;

/// The brief names a path under hooks/, a paths tag naming hooks, or a ticket beside a gate name.
pub fn touches_gate(prompt: &str) -> bool {
    re!(r"(?i)\bhooks[\\/]").is_match(prompt)
        || re!(r"(?i)\[paths:[^\]]*\bhooks\b").is_match(prompt)
        || (re!(r"\b[A-Z]+-T\d+\b").is_match(prompt) && re!(r"(?i)\b[a-z][\w-]*-(?:gate|guard)\b").is_match(prompt))
}

pub fn is_grounded_dispatch(call: &Dispatch) -> bool {
    ALWAYS_GROUNDED_TYPES.contains(&type_name(call).as_str()) || is_design_dispatch(call) || touches_gate(call.prompt)
}

fn line(m: &DecisionMiss) -> String {
    format!("  {} ({}) \"{}\" — {} words of its title are central to the brief ({})", m.id, m.source, head16(&m.title, MAX_TITLE_SHOWN), m.stems.len(), m.stems.join(", "))
}

pub fn decisions_block(call: &Dispatch, footer: &str) -> Result<Option<String>, Unavailable> {
    if !is_grounded_dispatch(call) {
        return Ok(None);
    }
    let misses = brief_decision_misses(call.root, call.prompt, call.env, call.kit_root)?;
    let Some(first) = misses.first() else { return Ok(None) };
    let mut lines = vec![
        format!("BLOCKED: this brief overlaps {} recorded decision(s) it never names (KIT-T1458).", misses.len()),
        format!("  agent: {}", call.agent_label()),
    ];
    lines.extend(misses.iter().map(line));
    lines.extend([
        String::new(),
        "A brief that proposes work a decision already ruled designs it twice or against the ruling; naming a neighbouring decision is not reading this one.".to_string(),
        "Read each (q show <id>), then name every one in the brief with what it is in plain words, and build on it:".to_string(),
        format!("  \"{} ({})\"", head16(&first.title, MAX_TITLE_SHOWN), first.id),
        format!("A {} tag clears a decision only by naming its id; \"none apply\" clears none it does not name.", RULINGS_CHECKED.form),
        String::new(),
        footer.to_string(),
    ]);
    Ok(Some(lines.join("\n")))
}
