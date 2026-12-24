//! Runs one JavaScript hook through `hooks/compat-run.mjs` and its Rust check on the same payload, each in its own
//! throwaway fixture, and reports where they differ in exit status, texts or files written.
//!
//! A fixture holds its own home, `CLAUDE_HOME`, state folders, registry, store and git repo, and its environment names
//! nothing of the machine's but what starting a program needs. Texts are compared by `differences` of
//! `hooks/shell-checks-harness.mjs`, which blanks fixture paths, times and pids; one row per line, so the first row it
//! returns is the first line that differs.
//!
//! # Comparing one hook
//!
//! Add `hook-parity = { path = "../hook-parity" }` under `[dev-dependencies]` of the port's crate, then in
//! `tests/parity.rs` (here for a crate `hook_query_gate` exporting `CHECK`):
//!
//! ```text
//! use hook_parity::{check_cases, tool_call};
//! use hook_query_gate::CHECK;
//! use serde_json::json;
//!
//! #[test]
//! fn the_port_answers_as_the_hook_does() {
//!     let reports = check_cases(CHECK, |_side| {}, &[
//!         tool_call("Bash", json!({ "command": "grep -rn PhysicsSim src/" })),
//!         tool_call("Bash", json!({ "command": "git status" })),
//!         json!({ "hook_event_name": "PreToolUse" }),
//!     ]);
//!     assert_eq!(reports[0].javascript.status, 2, "the case meant to refuse does");
//! }
//! ```
//!
//! The closure prepares each fixture (`side.write("repo/a.rs", "...")`, `side.git(&[...])`); `session_id` and `cwd`
//! are filled in. A case holds any event's fields. State carried from one event to the next needs one [`Pair`].
//!
//! Run it from `rust/`, in a build folder named after the crate, so it waits for no other writer's build. In a session
//! of the kit, the build-writer and build-shim exports come first, and no git call shares the command:
//!
//! ```sh
//! cd rust
//! export CARGO_TARGET_DIR="$PWD/target/lane-query-gate"   # hook-query-gate's lane; use your crate's name
//! cargo test -p hook-query-gate --test parity -j 4
//! ```
//!
//! # Deliberate differences
//!
//! Where the Rust is meant to answer otherwise (a hole closed, stricter only), `differences.json` says so, one entry
//! per case: `check` (the hook's name without `.mjs`), `input` (the part of the payload that brings it out, with its
//! `hook_event_name`), `javascript` and `rust` (each `status` and `says`, a text the output holds, "" for no output)
//! and `ticket`. A report passes ([`Report::assert_passes`]) when the two agree and nothing is listed, or differ as
//! the entry says; any other difference fails, and so does an entry that no longer differs. [`compare_listed`] runs a
//! hook's entries as cases. An entry whose `check` starts `lib:` is a difference below every hook, measured by this
//! crate's own tests.
//!
//! # A shell hook's ready cases
//!
//! A port's test is one line, run by name in the port's own crate (`hook-parity` as a dev-dependency):
//! `hook_parity::check_shell_hook(&TheCheck)` runs the calls of `hooks/shell-checks-parity*.test.mjs` at every event the
//! hook is wired to, and its listed differences. `hook_parity::check_transcripts(&TheCheck, &root, limit)`, with
//! `root` from [`transcripts_root`], compares the before-event of real calls from session transcripts: mark that test
//! `#[ignore]`, as it reads this machine. It prints nothing of a transcript but the one call that differs.

mod cases;
mod compare;
pub mod differences;
mod node;
mod rust_side;
mod shell;
mod side;
mod stays;
mod transcripts;

pub use cases::{check_cases, tool_call};
pub use compare::{compare, compare_listed, Pair, Report};
pub use node::node;
pub use rust_side::run_rust;
pub use shell::{check_shell_hook, ready_cases, seed_repos, seeded_pair, shell_reports, ShellCase};
pub use side::{kit_root, Side};
pub use transcripts::{check_transcripts, transcript_cases, transcripts_root};

/// What a hook run ended with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}
