//! The commands by name.

use kit_store::command::{Answer, Call};

/// Answers one command line, or `None` when the command's JavaScript has to; nothing is written then.
pub type Run = fn(&Call) -> Option<Answer>;

pub const COMMANDS: &[(&str, Run)] = &[
    ("t", kit_t::run),
    ("code-graph", kit_graph::run),
    ("cap", kit_cap::run),
    ("builds", kit_builds::run),
    ("publish", kit_publish::run),
    ("gate-strictness", kit_records::gate_strictness::run),
    ("asked", kit_records::asked::run),
    ("claims", kit_records::claims::run),
    ("rem", kit_records::rem::run),
    ("move-lines", kit_files::move_lines::run),
    ("restore-tree", kit_files::restore_tree::run),
    ("duplicates", kit_files::duplicates::run),
];
