//! PreToolUse (Bash, PowerShell, Grep): the retrieval gate (hooks/query-gate.mjs). A text tool that searches the `.ai`
//! work store, searches the source tree or reads lines of a named file is refused with the `q` call that does the same.

mod awk_program;
mod chain_producer;
mod gate;
mod git_grep_revision;
mod grep_tool_command;
mod grep_tool_note;
mod index_answerable;
mod js_regex;
mod judge;
mod literal_loops;
mod loop_search;
mod messages;
mod nested_quotes;
mod one_file_messages;
mod one_file_search;
mod pipe_tree_search;
mod registry_target;
mod text;

use hook_core::{Call, Check, Verdict};

pub const CHECK: &dyn Check = &QueryGate;

pub struct QueryGate;

impl Check for QueryGate {
    fn name(&self) -> &'static str {
        "query-gate"
    }

    fn check_id(&self) -> &'static str {
        gate::FAULT_CHECK
    }

    fn run(&self, call: &Call) -> Verdict {
        gate::run(call)
    }
}
