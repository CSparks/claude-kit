//! The unbounded catch-all store a session falls back to when no store is above its directory
//! (hooks/lib/unbounded.mjs). `cwd` and `start` are absolute.

use std::path::Path;

use kit_base::excluded_trees::{excluded_message, excluded_root, excluded_roots};
use kit_base::jspath::{self, Style};
use kit_base::{paths, Env};
use serde_json::{json, Value};

use crate::framework_store::framework_store_root;
use crate::registry::{read_registry, registry_path};

pub const UNBOUNDED_DIR: &str = "unbounded";

/// The configured `.ai` folder of the unbounded store, existing or not; empty when nothing configures one.
pub fn unbounded_ai_dir(env: &Env, cwd: &str) -> String {
    let resolve = |path: &str| jspath::resolve(Style::native(), cwd, &[path]);
    if let Some(dir) = env.non_empty("CLAUDE_KIT_UNBOUNDED_AI") {
        return resolve(dir);
    }
    let registry = read_registry(&registry_path(env));
    if let Some(dir) = registry.unbounded() {
        return resolve(dir);
    }
    registry.data_root().map_or_else(String::new, |root| jspath::join(Style::native(), &[&resolve(root), UNBOUNDED_DIR, ".ai"]))
}

/// The unbounded store's root, or None while it is unconfigured or has no config.yml.
pub fn unbounded_root(env: &Env, cwd: &str) -> Option<String> {
    let ai = unbounded_ai_dir(env, cwd);
    let initialized = !ai.is_empty() && Path::new(&jspath::join(Style::native(), &[&ai, "config.yml"])).exists();
    initialized.then(|| jspath::dirname(Style::native(), &ai))
}

pub fn is_unbounded(root: &str, env: &Env, cwd: &str) -> bool {
    let resolve = |path: &str| jspath::resolve(Style::native(), cwd, &[path]);
    !root.is_empty() && unbounded_root(env, cwd).is_some_and(|u| resolve(root) == resolve(&u))
}

/// The excluded root holding `start`, if any.
fn excluded(start: &str, env: &Env) -> Option<String> {
    let registry = read_registry(&registry_path(env));
    let roots = excluded_roots(&json!({ "excluded": Value::Array(registry.excluded) }));
    excluded_root(start, &roots, start).map(str::to_string)
}

/// The nearest store above `start`, a framework submodule's own store first, else the unbounded one; None in an
/// excluded tree or when nothing is configured.
pub fn resolve_store_root(start: &str, env: &Env) -> Option<String> {
    if excluded(start, env).is_some() {
        return None;
    }
    let nearest = paths::store_root(&jspath::resolve(Style::native(), start, &[]));
    framework_store_root(start, nearest.as_deref(), env).or(nearest).or_else(|| unbounded_root(env, start))
}

/// Why `start` resolved to no store at all.
pub fn no_store_message(start: &str, env: &Env) -> String {
    if let Some(off) = excluded(start, env) {
        return excluded_message(&off);
    }
    match unbounded_ai_dir(env, start).as_str() {
        "" => "no .ai/ above the cwd and no unbounded store configured (set CLAUDE_KIT_UNBOUNDED_AI, or `unbounded` in the project registry)".into(),
        ai => format!("the unbounded store at {ai} is not initialized — run scripts/init-unbounded.mjs"),
    }
}
