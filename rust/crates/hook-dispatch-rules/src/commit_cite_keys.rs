//! A commit's cited work-item key must belong to a store the commit answers to (hooks/lib/commit-cite-keys.mjs).

use std::path::Path;
use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::paths::store_root;
use kit_base::Env;
use kit_store::registry::{read_registry, registry_path};
use kit_store::tickets::id_utils::read_id_config;
use regex::Regex;

use crate::js::{re, unique};

/// The keys of every work-item id in `command`.
pub fn cited_keys(command: &str) -> Vec<String> {
    static CITE: LazyLock<Regex> = LazyLock::new(|| crate::js::regex(&format!(r"\b{ID_CITE_SRC}\b")));
    let key = re!(r"^(.+)-[TDNQRE]\d+$");
    unique(CITE.find_iter(command).filter_map(|m| key.captures(m.as_str()).map(|c| c[1].to_string())))
}

fn id_key(root: &str) -> String {
    read_id_config(&Path::new(root).join(".ai")).key
}

fn submodule_paths(root: &str) -> Vec<String> {
    let Ok(bytes) = std::fs::read(jspath::join(Style::native(), &[root, ".gitmodules"])) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    re!(r"(?m)^\s*path\s*=\s*([^\n\r]+?)\s*$").captures_iter(&text).map(|c| c[1].replace('\\', "/")).collect()
}

fn submodule_keys(root: &str, changed: &[String], env: &Env) -> Vec<String> {
    let registry = read_registry(&registry_path(env));
    let mut keys = Vec::new();
    for sub in submodule_paths(root) {
        if !changed.iter().any(|f| *f == sub || f.starts_with(&format!("{sub}/"))) {
            continue;
        }
        let dir = jspath::join(Style::native(), &[root, &sub]);
        if Path::new(&jspath::join(Style::native(), &[&dir, ".ai", "config.yml"])).exists() {
            keys.push(id_key(&dir));
        }
        if let Some(owner) = registry.project(jspath::basename(Style::native(), &sub)).and_then(store_root) {
            keys.push(id_key(&owner));
        }
    }
    keys.retain(|k| !k.is_empty());
    keys
}

#[derive(Clone, Debug, PartialEq)]
pub struct ForeignCite {
    pub cited: Vec<String>,
    pub expected: Vec<String>,
}

/// Set when every cited key is foreign; a repo with no key is not judged.
pub fn foreign_cite_problem(root: &str, changed: &[String], command: &str, env: &Env) -> Option<ForeignCite> {
    let own = id_key(root);
    let cited = cited_keys(command);
    if own.is_empty() || cited.is_empty() {
        return None;
    }
    let mut expected = vec![own];
    expected.extend(submodule_keys(root, changed, env));
    if cited.iter().any(|k| expected.contains(k)) {
        return None;
    }
    Some(ForeignCite { cited, expected: unique(expected) })
}
