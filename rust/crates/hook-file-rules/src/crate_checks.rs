//! What each writer's cargo check, build or clippy said about the crates it edits (hooks/lib/crate-checks.mjs). A
//! failed check names the live writer whose uncommitted edit holds the failing file, and a subagent that ends with an
//! edited crate its own last check did not cover, or covered and failed, is told once.

mod private;
mod records;
mod text;

pub use private::{private_passed_at, record_private, record_sent, sent_at};

pub use records::{
    committed_since, crate_dir_of, culprits, last_compiled,last_green, nudge_text,read_checks, record_check, uncommitted_files, unverified_crates, CheckRecord,
    Culprit, Uncommitted, Unverified, UnverifiedQuery,
};
pub use text::{
    cargo_compile, cargo_compiles, crate_check_args, error_files, exit_covers_every_compile, outcome_failed, was_killed,
    was_link_locked, Compile,
};

#[cfg(test)]
mod tests;
