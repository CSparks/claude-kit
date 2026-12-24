//! The work stores of the frameworks a repo adopts (scripts/q-framework.mjs `frameworkStores`). `searchScopes` waits for the
//! query model; the code-index roots stay JavaScript.

use std::path::Path;

use kit_base::jspath::{self, Style};

use crate::frameworks::frameworks::frameworks_for;
use crate::tickets::id_utils::read_id_config;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameworkStore {
    pub name: String,
    /// The store's ids key.
    pub scope: String,
    pub ai_dir: String,
}

/// Framework submodules of `root` carrying their own `.ai` with an ids key; `frameworks_dir` is the kit's `frameworks/`.
pub fn framework_stores(root: &str, frameworks_dir: &str) -> Vec<FrameworkStore> {
    let style = Style::native();
    frameworks_for(root, frameworks_dir)
        .into_iter()
        .filter_map(|framework| {
            let submodule = framework.submodule.filter(|s| !s.is_empty())?;
            let ai_dir = jspath::join(style, &[root, &submodule, ".ai"]);
            if !Path::new(&ai_dir).exists() {
                return None;
            }
            let scope = read_id_config(Path::new(&ai_dir)).key;
            let name = framework.name.filter(|n| !n.is_empty()).unwrap_or(submodule);
            (!scope.is_empty()).then_some(FrameworkStore { name, scope, ai_dir })
        })
        .collect()
}
