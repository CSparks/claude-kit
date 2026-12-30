//! `t`: the one writer of the structured parts of the `.ai` store (scripts/t.mjs, scripts/t-verbs.mjs). A verb checks its
//! words, changes the item's markdown file, stamps its history, and brings the board and the database level.

mod answer;
mod args;
mod cap_text;
mod comments;
mod config;
mod create;
mod criteria;
mod edit;
mod files;
mod item_file;
mod link;
mod new;
mod pattern;
mod reserve;
mod status;
mod usage;
mod verbs;
mod write_item;

pub use answer::run;
use answer::{key_of, thrown, Done, Task};
use kit_store::command::Stop;
