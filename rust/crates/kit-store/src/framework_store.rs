//! A session inside a framework's submodule checkout writes to the framework's store (hooks/lib/framework-store.mjs).
//! Every path argument is absolute.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;

use crate::git_state::web_url;
use crate::js::{pattern, DOT};
use crate::registry::{project_ai_dir, read_registry, registry_path, Registry};
use crate::store_link::store_root_of;
use crate::tickets::id_utils::read_id_config;

fn resolve(path: &str) -> String {
    jspath::resolve(Style::native(), path, &[])
}

fn within(dir: &str, parent: &str) -> bool {
    let (dir, parent) = (resolve(dir), resolve(parent));
    dir == parent || dir.starts_with(&format!("{parent}{}", Style::native().sep()))
}

/// Is the folder's `.git` a submodule's gitdir file.
pub fn is_submodule_checkout(dir: &str) -> bool {
    let gitdir = pattern!(&format!(r"(?m)^gitdir:\s*{DOT}*[\\/]modules[\\/]"));
    let marker = jspath::join(Style::native(), &[dir, ".git"]);
    Path::new(&marker).is_file() && std::fs::read(&marker).is_ok_and(|text| gitdir.is_match(&String::from_utf8_lossy(&text)))
}

/// The `origin` address in a checkout's own config, read without starting git. `Ok(None)` when there is none; an error
/// when a file is there and cannot be read.
fn origin_url(checkout: &str) -> std::io::Result<Option<String>> {
    let read = |path: &str| match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    let marker = jspath::join(Style::native(), &[checkout, ".git"]);
    let mut git_dir = marker.clone();
    if Path::new(&marker).is_file() {
        let text = read(&marker)?.unwrap_or_default();
        let Some(named) = text.trim().strip_prefix("gitdir:") else {
            return Ok(None);
        };
        git_dir = jspath::resolve(Style::native(), checkout, &[named.trim()]);
    }
    if let Some(common) = read(&jspath::join(Style::native(), &[&git_dir, "commondir"]))? {
        git_dir = jspath::resolve(Style::native(), &git_dir, &[common.trim()]);
    }
    let Some(config) = read(&jspath::join(Style::native(), &[&git_dir, "config"]))? else {
        return Ok(None);
    };
    let mut in_origin = false;
    let mut url = None;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_origin = line.replace(char::is_whitespace, "").starts_with("[remote\"origin\"]");
        } else if let Some((key, value)) = line.split_once('=').filter(|_| in_origin) {
            if key.trim().eq_ignore_ascii_case("url") {
                url = Some(value.trim().trim_matches('"').to_string());
            }
        }
    }
    Ok(url.filter(|u| !u.is_empty()))
}

/// One repository under its common spellings: scp, ssh, https or a local path, with or without `.git`.
fn repository(url: &str, checkout: &str) -> String {
    let address = web_url(url).unwrap_or_else(|| {
        if url.contains("://") {
            url.to_string()
        } else {
            let path = jspath::resolve(Style::native(), checkout, &[url]);
            jspath::realpath(&path).unwrap_or(path)
        }
    });
    let slashed = jspath::slashed(&address).to_lowercase();
    let trimmed = slashed.trim_end_matches('/');
    trimmed.strip_suffix(".git").unwrap_or(trimmed).to_string()
}

/// A folder that only shares a registered project's name is not that project: where both checkouts have an origin, it
/// is the same one. An unreadable config is no match.
fn same_repository(submodule: &str, registered: &str) -> bool {
    match (origin_url(submodule), origin_url(registered)) {
        (Ok(Some(a)), Ok(Some(b))) => repository(&a, submodule) == repository(&b, registered),
        (Ok(_), Ok(_)) => true,
        _ => false,
    }
}

/// The nearest folder from `start` up to (excluding) `limit` whose `.git` is a submodule's gitdir file.
fn submodule_root(start: &str, limit: Option<&str>) -> Option<String> {
    let mut dir = resolve(start);
    loop {
        if limit.is_some_and(|limit| resolve(&dir) == resolve(limit) || !within(&dir, limit)) {
            return None;
        }
        let marker = jspath::join(Style::native(), &[&dir, ".git"]);
        if Path::new(&marker).exists() {
            return is_submodule_checkout(&dir).then_some(dir);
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

/// The store has a project key, without which the database holds nothing under its name.
pub fn has_key(root: &str) -> bool {
    !read_id_config(Path::new(&jspath::join(Style::native(), &[root, ".ai"]))).key.is_empty()
}

/// The folder whose store is read for `root`: a framework folder with no project key gives way to the store that writes
/// made there go to.
pub fn keyed_root(root: &str, env: &Env) -> String {
    let owner = (!has_key(root)).then(|| framework_store_root(root, None, env)).flatten();
    owner.unwrap_or_else(|| root.to_string())
}

/// Where the framework `name` keeps what `holds` asks for: of its submodule folder and its registered store, the first
/// with a project key, else the first.
pub fn framework_home(submodule: Option<String>, name: &str, env: &Env, holds: impl Fn(&str) -> bool) -> Option<String> {
    let registry_file = registry_path(env);
    let registered = project_store_root(name, &read_registry(&registry_file), &registry_file);
    let found: Vec<String> = [submodule, registered].into_iter().flatten().filter(|dir| holds(dir)).collect();
    found.iter().find(|dir| has_key(dir)).or_else(|| found.first()).cloned()
}

/// The owning store root for a command acting in `start` whose nearest store is `nearest`, or None to keep `nearest`.
pub fn framework_store_root(start: &str, nearest: Option<&str>, env: &Env) -> Option<String> {
    let top = submodule_root(start, nearest)?;
    let registry_file = registry_path(env);
    let registry = read_registry(&registry_file);
    let name = jspath::basename(Style::native(), &top);
    if !same_repository(&top, registry.project(name)?) {
        return None;
    }
    let owner = project_store_root(name, &registry, &registry_file)?;
    nearest.is_none_or(|nearest| resolve(&owner) != resolve(nearest)).then_some(owner)
}
