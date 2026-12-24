//! What every hook check is written against. A check is a type with the [`Check`] trait: it reads one [`Call`] and
//! gives one [`Answer`]. It never prints, exits or reads the process: the core runs it, bounds its time, records it
//! and merges its answer with those of the other checks of the event.
//!
//! `rust/README.md`, "How to port a hook", shows a whole one.

pub mod answer;
pub mod call;
pub mod check;
pub mod payload;
pub mod testing;

pub use answer::{Answer, Fault};
pub use call::Call;
pub use check::{Check, CheckError, Verdict};
pub use payload::{Event, Payload, PayloadError};
