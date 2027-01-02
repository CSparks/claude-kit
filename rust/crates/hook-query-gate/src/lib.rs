//! PreToolUse (Bash, PowerShell, Grep): the retrieval gate (hooks/query-gate.mjs). A text tool that searches the `.ai`
//! work store, searches the source tree or reads lines of a named file is answered with the `q` call that does the same:
//! a refusal, or for a shell command proven to only read, a one-line note on a pass (KIT-D239); a plain read of a
//! named file gets the note beside other commands too. NOT COVERED: a line in doubt that no search leads is not judged,
//! and the refusal of one a search leads names no reason of the line reader.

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
mod mixed_read;
mod one_file_messages;
mod one_file_search;
mod pipe_tree_search;
mod registry_target;
mod scripted_edit;
mod text;

use hook_core::{Call, Check, Verdict};

pub const CHECK: &dyn Check = &QueryGate { notes_reads: true };

/// The gate's judgement alone: it refuses what [`CHECK`] would let a reading command do with a note.
pub const JUDGE: &dyn Check = &QueryGate { notes_reads: false };

pub struct QueryGate {
    notes_reads: bool,
}

impl Check for QueryGate {
    fn name(&self) -> &'static str {
        "query-gate"
    }

    fn check_id(&self) -> &'static str {
        gate::FAULT_CHECK
    }

    fn run(&self, call: &Call) -> Verdict {
        gate::run(call, self.notes_reads)
    }
}
