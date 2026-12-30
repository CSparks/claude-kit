//! The work-item database, read from the store files by [`fill`]. Hooks query it; they never list a store folder. The
//! files stay the source.

mod allowed;
pub mod fill;
mod front;
pub mod parse;
pub mod pending;
mod reader;
mod schema;
pub mod search;
pub mod select;
pub mod similar;
mod sync;
pub mod testing;
pub mod trail;

pub use front::{
    amendments, commented_tickets, decision_texts,front_held, fronts, fronts_behind, held_files, item_text, landed_and_open, open_counts, stamped,
    store_stamp, tickets_of_type, Front, Landed, Stamped, Wanted,
};
pub use reader::{documents, is_indexed, items, refreshing, unchanged, warm, Document, Item, Query, Refresh, RELEASE_AFTER_MS};

use std::fmt;

use kit_base::jspath::{self, Style};
use kit_base::Env;

use crate::frameworks::block_once::first_sighting;
use crate::registry::registry_path;
use crate::tickets::id_utils::read_id_config;

const DB_ENV: &str = "CLAUDE_KIT_DB";
pub const CACHE_DIR: &str = "claude-kit-cache";
pub const DB_NAME: &str = "workflow.db";

/// The items of the project at `root` that `query` names (its scope is filled in here), each with its file's path.
pub fn project_items(env: &Env, root: &str, query: Query) -> Result<Vec<(Item, String)>, Unavailable> {
    let ai = jspath::join(Style::native(), &[root, ".ai"]);
    let scope = read_id_config(std::path::Path::new(&ai)).key;
    let found = items(env, &Query { scope: &scope, ..query })?;
    Ok(found.into_iter().map(|item| (jspath::join(Style::native(), &[&ai, &item.file]), item)).map(|(path, item)| (item, path)).collect())
}

/// The text of the items of the project at `root` in `stores`, less those in a `closed` status.
pub fn project_documents(env: &Env, root: &str, stores: &[&str], closed: &[&str]) -> Result<Vec<Document>, Unavailable> {
    let ai = jspath::join(Style::native(), &[root, ".ai"]);
    documents(env, &read_id_config(std::path::Path::new(&ai)).key, stores, closed)
}

/// What a hook says when the database could not answer: once a session, None after that.
pub fn say_once(env: &Env, session: &str, why: &Unavailable) -> Option<String> {
    first_sighting(&format!("cache-unavailable-{session}"), "said", env).then(|| format!("{why}\n"))
}

/// `defaultDbPath()`: one database per machine, beside the registry, whatever folder the kit runs from.
pub fn db_path(env: &Env) -> String {
    match env.non_empty(DB_ENV) {
        Some(path) => path.to_string(),
        None => jspath::join(Style::native(), &[&jspath::dirname(Style::native(), &registry_path(env)), CACHE_DIR, DB_NAME]),
    }
}

/// Why the database could not answer. A hook says it once and passes; it never falls back to the files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unavailable(pub String);

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "could not check: the work-item database did not answer ({})", self.0)
    }
}

impl std::error::Error for Unavailable {}
