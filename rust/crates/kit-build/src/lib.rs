//! The build runner: an agent's cargo call takes cores from the machine's build budget, compiles, and runs as written.
//!
//! It shares tickets, holds and edit windows with the runner under scripts/broker, so builds of both take turns. While a
//! build waits it reads files and makes system calls, and starts no program.

pub mod align;
pub mod align_extract;
pub mod carry_out;
pub mod child;
pub mod clean_guard;
pub mod clean_line;
pub mod command;
pub mod copy_runner;
pub mod entry;
pub mod edits_first;
pub mod error_pipe;
pub mod fix_turn;
pub mod job_pool;
pub mod known_break;
pub mod log;
pub mod log_entries;
pub mod log_reader;
pub mod log_text;
pub mod long_hold;
pub mod machine;
mod mark_cleared;
pub mod origin;
pub mod output_watch;
pub mod phase;
pub mod priority;
pub mod queue;
pub mod refusals;
pub mod replaced;
pub mod round;
pub mod run;
pub mod run_copy;
pub mod share;
pub mod slot;
pub mod stale_link;
mod untracked;
pub mod storage;
mod harness;
pub mod waiting;
pub mod window_gate;
