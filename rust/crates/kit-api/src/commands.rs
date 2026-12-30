//! The commands by name.

use kit_store::command::{Answer, Call};

/// Answers one command line, or `None` when the command's JavaScript has to; nothing is written then.
pub type Run = fn(&Call) -> Option<Answer>;

pub const COMMANDS: [(&str, Run); 3] = [("t", kit_t::run), ("cap", kit_cap::run), ("builds", kit_builds::run)];

pub fn command(name: &str) -> Option<Run> {
    COMMANDS.iter().find(|(known, _)| *known == name).map(|(_, run)| *run)
}
