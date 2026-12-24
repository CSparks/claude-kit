//! A session inside a framework's submodule checkout writes to the framework's store (hooks/lib/framework-store.mjs).
//! Every path argument is absolute.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;

use crate::js::{pattern, DOT};
use crate::registry::{project_ai_dir, read_registry, registry_path, Registry};
use crate::store_link::store_root_of;

fn resolve(path: &str) -> String {
    jspath::resolve(Style::native(), path, &[])
}

fn within(dir: &str, parent: &str) -> bool {
    let (dir, parent) = (resolve(dir), resolve(parent));
    dir == parent || dir.starts_with(&format!("{parent}{}", Style::native().sep()))
}

/// The nearest folder from `start` up to (excluding) `limit` whose `.git` is a submodule's gitdir file.
fn submodule_root(start: &str, limit: Option<&str>) -> Option<String> {
    let gitdir = pattern!(&format!(r"(?m)^gitdir:\s*{DOT}*[\\/]modules[\\/]"));
    let mut dir = resolve(start);
    loop {
        if limit.is_some_and(|limit| resolve(&dir) == resolve(limit) || !within(&dir, limit)) {
            return None;
        }
        let marker = jspath::join(Style::native(), &[&dir, ".git"]);
        if Path::new(&marker).exists() {
            if !Path::new(&marker).is_file() {
                return None;
            }
            let text = std::fs::read(&marker).ok()?;
            return gitdir.is_match(&String::from_utf8_lossy(&text)).then_some(dir);
        }
        let parent = jspath::dirname(Style::native(), &dir);
        if parent == dir {
            return None;
        }
        dir = parent;
    }
}

/// The store root of a registered project that has a store, or None.
pub fn project_store_root(name: &str, registry: &Registry, registry_file: &str) -> Option<String> {
    registry.project(name)?;
    let ai_dir = project_ai_dir(name, registry);
    if ai_dir.is_empty() || !Path::new(&jspath::join(Style::native(), &[&ai_dir, "config.yml"])).exists() {
        return None;
    }
    Some(store_root_of(name, &ai_dir, registry_file)).filter(|root| !root.is_empty())
}

/// The owning store root for a command acting in `start` whose nearest store is `nearest`, or None to keep `nearest`.
pub fn framework_store_root(start: &str, nearest: Option<&str>, env: &Env) -> Option<String> {
    let top = submodule_root(start, nearest)?;
    let registry_file = registry_path(env);
    let owner = project_store_root(jspath::basename(Style::native(), &top), &read_registry(&registry_file), &registry_file)?;
    nearest.is_none_or(|nearest| resolve(&owner) != resolve(nearest)).then_some(owner)
}
