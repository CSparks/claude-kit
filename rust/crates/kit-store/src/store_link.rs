//! A directory whose `.ai` is a given store (hooks/lib/store-link.mjs): a central store is reached as `<root>/.ai`
//! through a machine-local link beside the registry.

use std::path::Path;

use kit_base::jspath::{self, Style};

use crate::registry::{is_plain_name, Registry};

pub const STORE_ROOTS_DIR: &str = "claude-kit-store-roots";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn dirname(path: &str) -> String {
    jspath::dirname(Style::native(), path)
}

fn basename(path: &str) -> &str {
    jspath::basename(Style::native(), path)
}

fn real_dir(path: &str) -> Option<String> {
    jspath::realpath(path).map(|real| real.to_lowercase())
}

/// The registered project name a machine-local store root stands for. `registry_file` is the registry's path,
/// `registry` its content.
pub fn store_root_name<'a>(root: &'a str, registry: &Registry, registry_file: &str) -> Option<&'a str> {
    let parent = (!root.is_empty()).then(|| real_dir(&dirname(root))).flatten();
    if parent.is_none() || parent != real_dir(&join(&[&dirname(registry_file), STORE_ROOTS_DIR])) {
        return None;
    }
    Some(basename(root)).filter(|name| registry.project(name).is_some())
}

/// The checkout a store root's code lives in: the registered project for a machine-local store root, else `root`.
pub fn checkout_of_store_root(root: &str, registry: &Registry, registry_file: &str) -> String {
    store_root_name(root, registry, registry_file).and_then(|name| registry.project(name)).unwrap_or(root).to_string()
}

#[cfg(windows)]
fn link_dir(target: &str, link: &str) -> std::io::Result<()> {
    junction::create(target, link)
}

#[cfg(not(windows))]
fn link_dir(target: &str, link: &str) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

/// `unlinkSync` of a directory link: a Windows junction goes with `remove_dir`, which leaves its target alone.
fn unlink(link: &str) -> std::io::Result<()> {
    if cfg!(windows) {
        std::fs::remove_dir(link)
    } else {
        std::fs::remove_file(link)
    }
}

/// The parent of `ai_dir` when it is named `.ai`; else a machine-local folder whose `.ai` links to it, created or
/// repointed here. Empty when the link cannot be made.
pub fn store_root_of(name: &str, ai_dir: &str, registry_file: &str) -> String {
    if ai_dir.is_empty() {
        return String::new();
    }
    if basename(ai_dir) == ".ai" {
        return dirname(ai_dir);
    }
    if !is_plain_name(name) {
        return String::new();
    }
    let root = join(&[&dirname(registry_file), STORE_ROOTS_DIR, name]);
    let link = join(&[&root, ".ai"]);
    let make = || -> std::io::Result<()> {
        if Path::new(&link).exists() && real_dir(&link) == real_dir(ai_dir) {
            return Ok(());
        }
        if std::fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink()) {
            unlink(&link)?;
        }
        std::fs::create_dir_all(&root)?;
        link_dir(ai_dir, &link)
    };
    match make() {
        Ok(()) => root,
        Err(_) => String::new(),
    }
}
