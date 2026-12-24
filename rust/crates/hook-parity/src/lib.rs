//! Runs one JavaScript hook through `hooks/compat-run.mjs` and its Rust check on the same payload, each in its own
//! throwaway fixture, and reports where they differ in exit status, texts or files written.
//!
//! A fixture holds its own home, `CLAUDE_HOME`, state folders, registry, store and git repo, and its environment names
//! nothing of the machine's but what starting a program needs. Texts are compared by `differences` of
//! `hooks/shell-checks-harness.mjs`, which blanks fixture paths, times and pids; one row per line, so the first row it
//! returns is the first line that differs.

mod compare;
mod rust_side;
mod side;

pub use compare::{compare, Report};
pub use rust_side::run_rust;
pub use side::{kit_root, Side};

/// What a hook run ended with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}
