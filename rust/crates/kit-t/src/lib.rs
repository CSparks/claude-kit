//! `t`: the one writer of the structured parts of the `.ai` store (scripts/t.mjs, scripts/t-verbs.mjs). A verb checks its
//! words, changes the item's markdown file, stamps its history, and brings the board and the database level.

mod answer;
mod args;
mod cap_text;
mod comments;
mod config;
mod config_edit;
mod create;
mod criteria;
mod decision;
mod edit;
mod files;
pub mod filing;
mod inbox;
mod item_file;
pub mod lapsed;
mod link;
mod move_item;
mod new;
pub mod page;
mod pattern;
mod questions;
mod receipt;
mod red_tests;
mod reserve;
mod rule;
mod status;
mod usage;
mod verbs;
mod write_item;

pub use answer::{refused, run, turn, unserved_line};
use answer::{key_of, thrown, Done, Task};
pub use cap_text::slug;
use kit_store::command::Stop;

/// The kinds of item a project knows, from its settings.
pub fn classifications(ai: &str) -> Vec<String> {
    config::read(ai).classifications
}
