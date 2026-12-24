//! Judgements on a whole call: source writes, deletes, searches and claims on shared files.

use regex::Regex;

pub mod cmake_test_exe;
pub mod copy_landing;
pub mod delete_guidance;
pub mod delete_judge;
pub mod fed_code_writes;
pub mod given_code_writes;
pub mod heredoc;
pub mod hit_path_variables;
pub mod identical_renames;
pub mod in_place_test_runs;
pub mod inert_command;
pub mod kit_script_writes;
pub mod live_writers;
pub mod owns_untracked_file;
mod interpreter_flags;
mod plain_words;
mod reader_options;
mod reader_writes;
pub mod redirect_operands;
pub mod redirect_writes;
pub mod search_log;
pub mod search_outside;
pub mod search_shape;
pub mod search_targets;
mod sed_script;
pub mod shell_claims;
pub mod shell_snapshot;
pub mod shell_source_write;
pub mod store_search;
pub mod temp_argv_writes;
mod under;

#[cfg(test)]
mod stricter_tests;
#[cfg(test)]
mod tests;

/// A pattern written in this folder.
fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// A pattern written in this folder that needs lookaround.
fn around(source: &str) -> fancy_regex::Regex {
    fancy_regex::Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}
