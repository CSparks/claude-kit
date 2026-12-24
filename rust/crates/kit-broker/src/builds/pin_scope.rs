//! Which of a submodule's crates a pin delta touches (`changedCrates` and `submoduleCrates` of
//! scripts/broker/pin-scope.mjs, all a hook reaches). Scoping the pin's compile is the daemon's.

use std::sync::LazyLock;

use kit_base::Env;
use kit_shell::js::SPACE_CLASS;
use regex::Regex;

use crate::slots::git::{git, show_files};

static SECTION: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?m)^\[").ok());
static NAME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(&format!(r#"(?m)^[{SPACE_CLASS}]*name[{SPACE_CLASS}]*=[{SPACE_CLASS}]*"([^"]+)""#)).ok()
});
static IGNORED_DIR: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^(?:\.ai|\.claude|\.github|docs)/").ok());
static DOCS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i-u)\.(?:md|txt)$").ok());

fn matches(pattern: &Option<Regex>, text: &str) -> bool {
    pattern.as_ref().is_some_and(|p| p.is_match(text))
}

fn parent_of(path: &str) -> &str {
    path.rfind('/').map_or("", |at| &path[..at])
}

fn package_name(text: &str) -> Option<String> {
    let section = SECTION.as_ref()?.split(text).find(|s| s.starts_with("package]"))?;
    Some(NAME.as_ref()?.captures(section)?.get(1)?.as_str().to_string())
}

/// Every package `reference` holds, as (manifest folder, name), "" for the root.
fn packages_at(sub_cwd: &str, reference: &str, env: &Env) -> Vec<(String, String)> {
    let listed = git(&["ls-tree", "-r", "--name-only", "-z", reference], sub_cwd, env).out;
    let manifests: Vec<&str> = listed.split('\0').filter(|p| *p == "Cargo.toml" || p.ends_with("/Cargo.toml")).collect();
    let mut found: Vec<(String, String)> = Vec::new();
    for (path, text) in show_files(sub_cwd, reference, &manifests, env) {
        let Some(name) = package_name(&text) else { continue };
        let folder = parent_of(&path).to_string();
        match found.iter_mut().find(|(known, _)| *known == folder) {
            Some(row) => row.1 = name,
            None => found.push((folder, name)),
        }
    }
    found
}

/// The nearest enclosing package of `path`, read from the first ref that holds its manifest.
fn crate_of(packages: &[Vec<(String, String)>], path: &str) -> Option<String> {
    let mut folder = parent_of(path);
    loop {
        let name = packages.iter().find_map(|by_folder| by_folder.iter().find(|(f, _)| f == folder).map(|(_, name)| name.clone()));
        if name.is_some() || folder.is_empty() {
            return name;
        }
        folder = parent_of(folder);
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changed {
    /// Each once, in the order first touched.
    pub crates: Vec<String>,
    pub unmapped: Vec<String>,
}

pub fn changed_crates(sub_cwd: &str, refs: &[&str], files: &[&str], env: &Env) -> Changed {
    let packages: Vec<_> = refs.iter().map(|r| packages_at(sub_cwd, r, env)).collect();
    let mut changed = Changed::default();
    for raw in files {
        let path = raw.replace('\\', "/");
        match crate_of(&packages, &path) {
            Some(name) if !changed.crates.contains(&name) => changed.crates.push(name),
            Some(_) => {}
            None if !matches(&IGNORED_DIR, &path) && !matches(&DOCS, &path) => changed.unmapped.push(path),
            None => {}
        }
    }
    changed
}

/// The names of every crate the submodule holds at `reference`, each once.
pub fn submodule_crates(sub_cwd: &str, reference: &str, env: &Env) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (_, name) in packages_at(sub_cwd, reference, env) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

#[cfg(test)]
#[path = "pin_scope_tests.rs"]
mod tests;
