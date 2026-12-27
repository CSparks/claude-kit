//! A session transcript as the hooks ask about it: the entries of the current turn, digested, and a few facts of the
//! whole session. The raw text is not kept. [`shared`] reads each line of a growing file once, however many hooks and
//! events ask.

mod compaction;
mod digest;
mod reader;
pub mod refusal;
mod turns;
mod whole;

pub use compaction::unread_since_compaction;
pub use digest::{said, Digest, Entry, Item, UserEntry};
pub use reader::{read, shared, Reading, FIRST_READ_BUDGET_MS, IDLE_MS, MOST_TRANSCRIPTS};
pub use whole::{whole_rows, whole_text, WholeRow};
