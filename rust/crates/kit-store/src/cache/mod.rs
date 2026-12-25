//! The work-item database the JavaScript hydrates from the store files (scripts/hydrate-db.mjs). Hooks query it; they
//! never list a store folder. This crate only reads it: the files stay the source and the JavaScript the one parser.

pub mod pending;
mod reader;

pub use reader::{is_indexed, items, unchanged, warm, Item, Query, RELEASE_AFTER_MS};

use std::fmt;

use kit_base::jspath::{self, Style};
use kit_base::Env;

use crate::registry::registry_path;

const DB_ENV: &str = "CLAUDE_KIT_DB";
pub const CACHE_DIR: &str = "claude-kit-cache";
pub const DB_NAME: &str = "workflow.db";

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
