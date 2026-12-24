//! Git against a checkout the census did not create (framework-drift/safe-git.mjs). Git is given exactly the paths that
//! were judged, hardened on the command line, with no inherited `GIT_*` variable.

use std::path::Path;

use kit_base::exec::git;
use kit_base::jspath::{self, Style};
use kit_base::stat_cache::cache_dir;
use kit_base::Env;

use super::git_dir_check::{git_paths, GitPaths};
use super::repo_config_check::inert_config;
use crate::Host;

const EMPTY_HOOKS: &str = "empty-hooks";
const CHECKOUT_FLAG: &str = "-C";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The checked paths of a checkout whose config passes the allowlist.
fn verified_paths(path: &str) -> Option<GitPaths> {
    let paths = git_paths(path)?;
    let configs = [join(&[&paths.common_dir, "config"]), join(&[&paths.common_dir, "config.worktree"]), join(&[&paths.git_dir, "config.worktree"])];
    let inert = configs.iter().all(|file| !Path::new(file).exists() || std::fs::read(file).is_ok_and(|bytes| inert_config(&String::from_utf8_lossy(&bytes))));
    inert.then_some(paths)
}

/// True when the checkout's git paths are exact and every config file git would read there is inert.
pub fn verified_git_dir(path: &str) -> bool {
    verified_paths(path).is_some()
}

fn hardened_env(env: &Env, paths: &GitPaths) -> Env {
    let mut out = env.clone();
    let inherited: Vec<String> = env.iter().filter(|(name, _)| name.starts_with("GIT_")).map(|(name, _)| name.to_string()).collect();
    for name in &inherited {
        out.remove(name);
    }
    out.set("GIT_TERMINAL_PROMPT", "0");
    out.set("GIT_OPTIONAL_LOCKS", "0");
    out.set("GIT_DIR", &paths.git_dir);
    out.set("GIT_COMMON_DIR", &paths.common_dir);
    out.set("GIT_WORK_TREE", &paths.work_tree);
    out
}

/// Standard output, "" on any failure or when the checkout named after `-C` is not verified. Starts one git.
pub fn safe_git(args: &[&str], host: Host) -> String {
    let checkout = args.iter().position(|a| *a == CHECKOUT_FLAG).and_then(|at| args.get(at + 1));
    let Some(paths) = checkout.and_then(|path| verified_paths(path)) else { return String::new() };
    let hooks = join(&[&cache_dir(host.env, host.kit_root), EMPTY_HOOKS]);
    // git finds no hooks at a missing path either.
    let _ = std::fs::create_dir_all(&hooks);
    let hooks = format!("core.hooksPath={hooks}");
    let mut hardened = vec![
        "-c", "safe.bareRepository=explicit", "-c", "core.fsmonitor=false", "-c", &hooks, "-c", "core.pager=cat",
        "-c", "diff.ignoreSubmodules=all", "-c", "status.submoduleSummary=false",
    ];
    hardened.extend_from_slice(args);
    git(&hardened, &paths.work_tree, &hardened_env(host.env, &paths))
}
