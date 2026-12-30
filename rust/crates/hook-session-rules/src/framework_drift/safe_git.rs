//! Git against a checkout the census did not create (framework-drift/safe-git.mjs). Git is given exactly the paths that
//! were judged, hardened on the command line, with no inherited `GIT_*` variable.

use kit_base::jspath::{self, Style};
use kit_base::stat_cache::cache_dir;
use kit_base::{local_files, Env};

use super::git_dir_check::{git_paths, git_paths_within, GitPaths};
use super::repo_config_check::inert_config;
use crate::git_answer::{ask, Answer};
use crate::Host;

const EMPTY_HOOKS: &str = "empty-hooks";
/// A hooks path no hook can be found under, for a caller with no cache folder.
const NO_HOOKS: &str = "/dev/null";
const CHECKOUT_FLAG: &str = "-C";
const CALL_LIMIT_MS: u64 = 30_000;
const GIT_PREFIX: &str = "GIT_";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The paths, when every config file git would read through them is inert.
fn with_inert_config(paths: GitPaths) -> Option<GitPaths> {
    let configs = [join(&[&paths.common_dir, "config"]), join(&[&paths.common_dir, "config.worktree"]), join(&[&paths.git_dir, "config.worktree"])];
    let inert = configs.iter().all(|file| match local_files::read(file) {
        Ok(bytes) => inert_config(&String::from_utf8_lossy(&bytes)),
        Err(why) => why.kind() == std::io::ErrorKind::NotFound,
    });
    inert.then_some(paths)
}

fn verified_paths(path: &str) -> Option<GitPaths> {
    git_paths(path).and_then(with_inert_config)
}

/// True when the checkout's git paths are exact and every config file git would read there is inert.
pub fn verified_git_dir(path: &str) -> bool {
    verified_paths(path).is_some()
}

/// The folder a repository's own content names as `sub`, `None` when it is not inside `root`, by name or through a
/// link.
pub fn contained(root: &str, sub: &str) -> Option<String> {
    let style = Style::native();
    if sub.is_empty() || jspath::is_absolute(style, sub) {
        return None;
    }
    let inside = |dir: &str, top: &str| dir.strip_prefix(top).is_some_and(|rest| rest.starts_with(style.sep()));
    let root = jspath::normalize(style, root);
    let dir = jspath::resolve(style, &root, &[sub]);
    let linked_out = match (jspath::realpath(&dir), jspath::realpath(&root)) {
        (Some(real_dir), Some(real_root)) => !inside(&real_dir, &real_root),
        _ => false,
    };
    (inside(&dir, &root) && !linked_out).then_some(dir)
}

/// The checked paths of the folder `sub` of the checkout at `root`: inside it, its git directory inside it too, its
/// config inert. Git runs in a submodule folder only through these.
pub(crate) fn submodule_checkout(root: &str, sub: &str) -> Option<GitPaths> {
    let dir = contained(root, sub)?;
    git_paths_within(&dir, root).and_then(with_inert_config)
}

fn hardened_env(env: &Env, paths: &GitPaths) -> Env {
    let mut out = env.clone();
    let windows = env.is_windows();
    let is_git = |name: &str| {
        let prefix = name.get(..GIT_PREFIX.len()).unwrap_or("");
        if windows { prefix.eq_ignore_ascii_case(GIT_PREFIX) } else { prefix == GIT_PREFIX }
    };
    let inherited: Vec<String> = env.iter().filter(|(name, _)| is_git(name)).map(|(name, _)| name.to_string()).collect();
    for name in &inherited {
        out.remove(name);
    }
    out.set("GIT_TERMINAL_PROMPT", "0");
    out.set("GIT_DIR", &paths.git_dir);
    out.set("GIT_COMMON_DIR", &paths.common_dir);
    out.set("GIT_WORK_TREE", &paths.work_tree);
    out
}

fn run_hardened(paths: &GitPaths, args: &[&str], hooks: &str, env: &Env) -> Answer {
    let hooks = format!("core.hooksPath={hooks}");
    let mut hardened = vec![
        "-c", "safe.bareRepository=explicit", "-c", "core.fsmonitor=false", "-c", "core.preloadIndex=false", "-c", &hooks, "-c", "core.pager=cat",
        "-c", "diff.ignoreSubmodules=all", "-c", "status.submoduleSummary=false",
    ];
    hardened.extend_from_slice(args);
    ask(&hardened, &paths.work_tree, &hardened_env(env, paths), CALL_LIMIT_MS)
}

/// Hardened git in a checkout already judged. Starts one git.
pub(crate) fn in_checkout(paths: &GitPaths, args: &[&str], env: &Env) -> Answer {
    run_hardened(paths, args, NO_HOOKS, env)
}

/// `Failed` as well when the checkout named after `-C` is not verified. Starts one git.
pub fn safe_git(args: &[&str], host: Host) -> Answer {
    let checkout = args.iter().position(|a| *a == CHECKOUT_FLAG).and_then(|at| args.get(at + 1));
    let Some(paths) = checkout.and_then(|path| verified_paths(path)) else { return Answer::Failed };
    let hooks = join(&[&cache_dir(host.env, host.kit_root), EMPTY_HOOKS]);
    // git finds no hooks at a missing path either.
    let _ = std::fs::create_dir_all(&hooks);
    run_hardened(&paths, args, &hooks, host.env)
}
