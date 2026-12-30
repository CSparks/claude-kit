//! Ticket text and ids, the agent roster, model tags and the ledger of tool writes.
//! `hooks/lib.mjs` is a barrel with no twin: callers name the modules.

pub mod agent_roster;
pub mod anchor_guard;
pub mod check_fault;
pub mod dispatch_ladder;
pub mod evidence;
pub mod frontmatter;
pub mod gate_tokens;
pub mod id_checks;
pub mod id_utils;
pub mod item_lookup;
pub mod js_text;
pub mod kit_bugs;
pub mod lapse_rule;
pub mod md_body;
pub mod model_refresh_paths;
pub mod model_tag;
pub mod tool_list;
pub mod tool_text;
pub mod tool_write_compact;
pub mod tool_write_ledger;

#[cfg(test)]
mod tests;
