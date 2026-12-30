//! Judgements on a whole call: searches, claims on shared files, and the small readings other hooks share.

use regex::Regex;

pub mod cmake_test_exe;
pub mod delete_guidance;
pub mod heredoc;
pub mod identical_renames;
pub mod in_place_test_runs;
pub mod named_file;
pub mod redirect_operands;
pub mod search_log;
pub mod search_outside;
pub mod search_shape;
pub mod search_targets;
pub mod shell_claims;
pub mod shell_snapshot;
pub mod store_search;
mod under;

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
