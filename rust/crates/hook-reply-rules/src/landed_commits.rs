//! Which commits count as landed work, and where each stands (hooks/lib/landed-commits.mjs). Every function here runs
//! git.

use std::collections::HashSet;

use kit_base::Env;

pub const TURN_SKEW_MS: i64 = 1500;
/// The turn-state slot holding the landing alert's last listing.
pub const LAND_SLOT: &str = "land";
pub const PUSHED: &str = "pushed";
pub const NOT_PUSHED: &str = "not pushed";
pub const LOCAL_ONLY: &str = "local only (no remote)";
/// Extensions whose presence makes a commit real work.
pub const CODE: &[&str] = &[
    "ts", "tsx", "js", "jsx", "mjs", "cjs", "rs", "py", "go", "java", "rb", "php", "cs", "swift", "kt", "c", "cc", "cpp", "cxx", "h",
    "hpp", "css", "scss", "sass", "less", "vue", "svelte", "sql",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    /// The ticket and decision ids the subject cites, each once.
    pub ids: Vec<String>,
    pub author_email: String,
    pub committed_ms: i64,
}

/// Which commits to list. `skew_ms` widens the window backwards; a non-empty `author` keeps that email only;
/// `own_only` keeps the commits this clone made itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct Window<'a> {
    pub since_ms: i64,
    pub skew_ms: i64,
    pub author: &'a str,
    pub own_only: bool,
}

/// Every commit committed at or after `since_ms - skew_ms`, newest first.
pub fn commits_since(_root: &str, _window: &Window, _env: &Env) -> Vec<Commit> {
    todo!()
}

/// The shas this clone committed, cherry-picked or rebased itself in the window.
pub fn made_locally(_root: &str, _since_ms: i64, _skew_ms: i64, _env: &Env) -> HashSet<String> {
    todo!()
}

/// False for a commit that changed only the `.ai` store. `sha` is usually "HEAD".
pub fn touches_project_files(_root: &str, _sha: &str, _env: &Env) -> bool {
    todo!()
}

/// `commits_since` narrowed to real-work commits.
pub fn landed_since(_root: &str, _window: &Window, _env: &Env) -> Vec<Commit> {
    todo!()
}

pub fn landed_this_turn(root: &str, turn_start_ms: i64, env: &Env) -> Vec<Commit> {
    landed_since(root, &Window { since_ms: turn_start_ms, skew_ms: TURN_SKEW_MS, author: "", own_only: true }, env)
}

/// True when the repo has a remote and nothing is unpushed anywhere.
pub fn is_pushed(_root: &str, _env: &Env) -> bool {
    todo!()
}

/// `PUSHED`, `NOT_PUSHED` or `LOCAL_ONLY` for one commit.
pub fn commit_state(_root: &str, _sha: &str, _env: &Env) -> &'static str {
    todo!()
}

/// Absolute paths of every initialized submodule, nested ones too.
pub fn submodules_of(_root: &str, _env: &Env) -> Vec<String> {
    todo!()
}
