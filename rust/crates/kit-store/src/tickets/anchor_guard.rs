//! Refuses an automatic write through a link into the resume anchor (hooks/lib/anchor-guard.mjs). The only link
//! target allowed for `.ai` is one the registry configures for this repo or for the project this machine-local store
//! root stands for, or the unbounded store for its own root.

use std::fs;
use std::path::Path;

use kit_base::jspath::{self, Style};

use crate::registry::Registry;
use crate::store_link::store_root_name;

const DATA_PROJECTS_DIR: &str = "projects";

/// True when anything, a dangling link included, sits at `path`.
pub fn lexists(path: &str) -> bool {
    fs::symlink_metadata(path).is_ok()
}

pub(crate) fn is_link(path: &str) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

fn same_dir(a: &str, b: &str) -> bool {
    jspath::realpath(a).is_some_and(|real| jspath::realpath(b) == Some(real))
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn project_name(name: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    name.starts_with(word) && name.chars().all(|c| word(c) || c == '.' || c == '-') && !name.contains("..")
}

/// `<dataRoot>/projects/<name>` as a real path, only for a plain name whose folder really sits under it.
fn project_mount(data_root: &str, name: &str) -> Option<String> {
    if !project_name(name) {
        return None;
    }
    let data = jspath::realpath(data_root)?;
    let projects = jspath::realpath(&join(&[data_root, DATA_PROJECTS_DIR]))?;
    let mount = jspath::realpath(&join(&[data_root, DATA_PROJECTS_DIR, name]))?;
    let under = projects == join(&[&data, DATA_PROJECTS_DIR]) && mount != projects && Path::new(&mount).starts_with(&projects);
    under.then_some(mount)
}

fn configured_mounts(root: &str, registry: &Registry, registry_file: &str, unbounded_ai: Option<&str>) -> Vec<String> {
    let mut mounts = Vec::new();
    if let Some(data_root) = registry.data_root() {
        let stands_for = store_root_name(root, registry, registry_file);
        for name in registry.projects.keys() {
            if stands_for == Some(name.as_str()) || registry.project(name).is_some_and(|repo| same_dir(repo, root)) {
                mounts.extend(project_mount(data_root, name));
            }
        }
    }
    if let Some(unbounded) = unbounded_ai.filter(|dir| !dir.is_empty()) {
        if same_dir(root, &jspath::dirname(Style::native(), unbounded)) {
            mounts.push(unbounded.to_string());
        }
    }
    mounts
}

/// Fails when `.ai/SESSION.md` is a link, or `.ai` is a link that does not lead to a configured store.
pub fn assert_safe_anchor(root: &str, registry: &Registry, registry_file: &str, unbounded_ai: Option<&str>) -> Result<(), String> {
    let store = join(&[root, ".ai"]);
    if is_link(&store) && !configured_mounts(root, registry, registry_file, unbounded_ai).iter().any(|mount| same_dir(mount, &store)) {
        return Err(format!("{store} is a link that does not lead to this project's configured store; the anchor is not written through it"));
    }
    let anchor = join(&[&store, "SESSION.md"]);
    if is_link(&anchor) {
        return Err(format!("{anchor} is a link; the anchor is not written through it"));
    }
    Ok(())
}

/// Fails when the backup folder or its `.gitignore` is a link, or the folder's real path leaves `.ai`.
pub fn assert_safe_backup_folder(ai_dir: &str, folder: &str) -> Result<(), String> {
    for path in [folder.to_string(), join(&[folder, ".gitignore"])] {
        if is_link(&path) {
            return Err(format!("{path} is a link; backups are not written through it"));
        }
    }
    let (Some(inside), Some(base)) = (jspath::realpath(folder), jspath::realpath(ai_dir)) else { return Ok(()) };
    if !Path::new(&inside).starts_with(&base) {
        return Err(format!("{folder} resolves outside {ai_dir}; backups are not written there"));
    }
    Ok(())
}
