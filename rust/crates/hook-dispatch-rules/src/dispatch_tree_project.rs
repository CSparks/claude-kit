//! The `tree-project-dispatch` check of the dispatch gate (hooks/dispatch-tree-project.mjs).

use std::path::Path;

use kit_base::paths::store_root;
use kit_store::questions::dispatch_target::same_tree;
use kit_store::registry::{read_registry, registry_path};
use kit_store::tickets::gate_tokens::MAINTAINER_TREE;
use kit_store::tickets::id_utils::read_id_config;

use crate::commit_cite_keys::cited_keys;
use crate::context::Dispatch;

pub const TREE_PROJECT_CHECK: &str = "tree-project-dispatch";

fn slash(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// `(name, key)` of the registered project whose checkout `tree` is.
fn owner_of(call: &Dispatch, tree: &str) -> Option<(String, String)> {
    let registry = read_registry(&registry_path(call.env));
    let (name, dir) = registry.projects.iter().filter_map(|(name, dir)| Some((name, dir.as_str()?))).find(|(_, dir)| same_tree(dir, tree))?;
    let key = read_id_config(&Path::new(&store_root(dir)?).join(".ai")).key;
    (!key.is_empty()).then(|| (name.clone(), key))
}

pub fn tree_project_block(call: &Dispatch, read_only: bool, footer: &str) -> Option<String> {
    if read_only || MAINTAINER_TREE.is_in(call.prompt) {
        return None;
    }
    let tree = call.declared_tree();
    if tree.is_empty() || same_tree(&tree, call.root) || slash(&tree).starts_with(&format!("{}/", slash(call.root))) {
        return None;
    }
    let (name, key) = owner_of(call, &tree)?;
    if cited_keys(call.prompt).contains(&key) {
        return None;
    }
    Some(
        [
            format!("BLOCKED: [tree: {tree}] is the checkout of project {name}, and this brief cites no {key}- ticket (KIT-T1114)."),
            format!("  session project: {}", call.root),
            String::new(),
            "A writer in another project's checkout works on that project's ticket. Borrowing a game's checkout as a scratch copy of".to_string(),
            "something else is refused.".to_string(),
            String::new(),
            format!("Fix: brief the work from a ticket of {name} (cite its {key}-T### id), or write in your own checkout."),
            format!("Only on the maintainer's words: include {} in the prompt.", MAINTAINER_TREE.form),
            String::new(),
            footer.to_string(),
        ]
        .join("\n"),
    )
}
