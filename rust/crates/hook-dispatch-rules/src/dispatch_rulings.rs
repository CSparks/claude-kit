//! The `rulings-checked` check of the dispatch gate (hooks/dispatch-rulings.mjs).

use kit_base::jstext;
use kit_store::cache::Unavailable;
use kit_store::dispatch::inbox_rulings::{pending_notes, unpromoted_rulings};
use kit_store::dispatch::ruling_messages::plan_block;
use kit_store::tickets::gate_tokens::RULINGS_CHECKED;

use crate::context::Dispatch;
use crate::js::{first, re};

pub const RULINGS_CHECK: &str = "rulings-checked";
const PLAN_JOB: &str = "plan";
const ANALYTICAL_TYPES: [&str; 5] = ["plan", "analyst", "analyst-max", "researcher", "explore"];

/// The agent type without its plugin prefix, lower-cased.
pub fn type_name(call: &Dispatch) -> String {
    let given = first(call.input, &["subagent_type", "agent_type"]);
    jstext::trim(given.rsplit(':').next().unwrap_or("")).to_lowercase()
}

/// Job `plan`, or an analytical agent briefed with design words.
pub fn is_design_dispatch(call: &Dispatch) -> bool {
    if call.job() == PLAN_JOB {
        return true;
    }
    ANALYTICAL_TYPES.contains(&type_name(call).as_str())
        && re!(r"(?i)\b(?:design(?:s|ing)?|architect(?:ure|ural)?|master plan|plan(?:ning)? (?:the|a|for)|propos(?:e|al|als)|blueprint|data model|storage model|spec(?:ification)?)\b")
            .is_match(&format!("{}\n{}", call.prompt, call.description()))
}

/// `user` is the maintainer's name as `kit_base::identity::resolve_user` gives it. An `Err` is a database that did not
/// answer: the dispatch passes and the caller says why.
pub fn rulings_block(call: &Dispatch, footer: &str, now_ms: i64, user: &str) -> Result<Option<String>, Unavailable> {
    if !is_design_dispatch(call) {
        return Ok(None);
    }
    let pending = pending_notes(call.env, call.root)?.len();
    if pending == 0 || RULINGS_CHECKED.is_in(call.prompt) {
        return Ok(None);
    }
    let agent = first(call.input, &["subagent_type", "agent_type"]);
    let rulings = unpromoted_rulings(call.env, call.root, now_ms, user)?;
    Ok(Some([plan_block(&rulings, agent, pending), String::new(), footer.to_string()].join("\n")))
}
