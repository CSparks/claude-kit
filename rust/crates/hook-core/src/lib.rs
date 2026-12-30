//! What every hook check is written against. A check is a type with the [`Check`] trait: it reads one [`Call`] and
//! gives one [`Answer`]. It never prints, exits or reads the process: the core runs it, bounds its time, records it
//! and merges its answer with those of the other checks of the event ([`Runner`]).
//!
//! `rust/README.md`, "How to port a hook", shows a whole one.

pub mod answer;
pub mod bounded;
pub mod budget;
pub mod call;
pub mod check;
pub mod far_path;
pub mod heartbeat;
mod lanes;
pub mod merge;
pub mod outcome;
pub mod payload;
pub mod readings;
pub mod riders;
pub mod run;
pub mod runs;
pub mod strictness;
pub mod testing;
pub mod threads;
pub mod unrewritten;
pub mod wiring;

pub use answer::{Answer, Fault};
pub use budget::Budget;
pub use call::Call;
pub use check::{Check, CheckError, Verdict};
pub use outcome::Outcome;
pub use payload::{Event, Payload, PayloadError};
pub use readings::judged;
pub use run::Runner;
pub use runs::Run;
