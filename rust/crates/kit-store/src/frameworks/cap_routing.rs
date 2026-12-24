//! The routing table of captures (scripts/cap-routing.mjs): every registered project with the names that stand for it.
//! The name matching and taxonomy readers serve only `cap` and `q`, which stay JavaScript.

use std::path::Path;

use crate::registry::{project_ai_dirs, Registry};
use crate::tickets::id_utils::read_id_config;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub name: String,
    pub ai_dir: String,
    /// The id key (`KIT`), empty when the config has none.
    pub key: String,
    /// The lowercased name and key, each once.
    pub aliases: Vec<String>,
}

/// Empty for a broken registry, so routing degrades to the working directory alone.
pub fn project_table(registry: &Registry) -> Vec<Project> {
    project_ai_dirs(registry)
        .into_iter()
        .map(|(name, ai_dir)| {
            let key = read_id_config(Path::new(&ai_dir)).key;
            let mut aliases = vec![name.to_lowercase()];
            if !key.is_empty() && !aliases.contains(&key.to_lowercase()) {
                aliases.push(key.to_lowercase());
            }
            Project { name, ai_dir, key, aliases }
        })
        .collect()
}
