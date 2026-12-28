//! The build runner: an agent's cargo call takes cores from the machine's build budget, compiles, and runs as written.
//!
//! It shares tickets, holds and edit windows with the runner under scripts/broker, so builds of both take turns. While a
//! build waits it reads files and makes system calls, and starts no program.

pub mod fix_turn;
pub mod long_hold;
pub mod machine;
pub mod origin;
pub mod queue;
pub mod slot;
pub mod waiting;
pub mod window_gate;
