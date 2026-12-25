//! A session transcript as the hooks ask about it: the entries of the current turn, digested, and a few facts of the
//! whole session. The raw text is not kept. [`shared`] reads each line of a growing file once, however many hooks and
//! events ask.

mod digest;
mod reader;
pub mod refusal;

pub use digest::{said, Digest, Entry, Item, UserEntry};
pub use reader::{read, shared, Reading, FIRST_READ_BUDGET_MS, IDLE_MS, MOST_TRANSCRIPTS};
