//! Which commits count as landed work, and where each stands (hooks/lib/landed-commits.mjs). Every function here runs
//! git.

use std::collections::HashSet;

use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::{exec, jstext, Env};

use crate::js::{pattern, regex};

pub const TURN_SKEW_MS: i64 = 1500;
const MS_PER_SEC: i64 = 1000;
const LOG_DEPTH: &str = "50";
/// The unit separator, safe inside a commit subject.
const FIELD_SEP: char = '\x1f';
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

fn git(root: &str, args: &[&str], env: &Env) -> String {
    let mut all = vec!["-C", root];
    all.extend_from_slice(args);
    exec::git(&all, root, env)
}

/// True only when git answered and listed nothing: a read that fails or runs out of time proves no commit pushed.
fn lists_none(root: &str, args: &[&str], env: &Env) -> bool {
    let mut all = vec!["-C", root];
    all.extend_from_slice(args);
    let read = exec::git_try(&all, root, env);
    read.ok && jstext::trim(&read.out).is_empty()
}

fn cited(subject: &str) -> Vec<String> {
    static CITE: std::sync::LazyLock<::regex::Regex> = std::sync::LazyLock::new(|| regex(ID_CITE_SRC));
    let mut ids: Vec<String> = Vec::new();
    for found in CITE.find_iter(subject) {
        if !ids.iter().any(|id| id == found.as_str()) {
            ids.push(found.as_str().to_string());
        }
    }
    ids
}

fn names_of(root: &str, sha: &str, format: &str, env: &Env) -> Vec<String> {
    git(root, &["show", "--name-only", format, sha], env).split('\n').map(str::to_string).collect()
}

/// A commit is real work when it touches a code file or cites an id.
fn is_real_work(root: &str, commit: &Commit, env: &Env) -> bool {
    !commit.ids.is_empty()
        || names_of(root, &commit.sha, "--pretty=format:", env)
            .iter()
            .any(|file| CODE.contains(&file.rsplit('.').next().unwrap_or("").to_lowercase().as_str()))
}

/// False for a commit that changed only the `.ai` store. `sha` is usually "HEAD".
pub fn touches_project_files(root: &str, sha: &str, env: &Env) -> bool {
    names_of(root, sha, "--format=", env).iter().any(|name| !name.is_empty() && !name.starts_with(".ai/"))
}

/// Every commit committed at or after `since_ms - skew_ms`, newest first. The times are compared here, so the order of
/// the commits' dates does not matter.
pub fn commits_since(root: &str, window: &Window, env: &Env) -> Vec<Commit> {
    let format = format!("--pretty=%H{FIELD_SEP}%h{FIELD_SEP}%ct{FIELD_SEP}%ae{FIELD_SEP}%s");
    let raw = git(root, &["log", &format, "-n", LOG_DEPTH], env);
    let tolerance = window.since_ms - window.skew_ms;
    let commit = |line: &str| {
        let mut fields = line.split(FIELD_SEP);
        let (sha, short_sha, time, email) = (fields.next()?, fields.next()?, fields.next()?, fields.next()?);
        let subject = fields.next().unwrap_or("");
        let committed_ms = time.parse::<i64>().ok()?.checked_mul(MS_PER_SEC)?;
        if sha.is_empty() || committed_ms < tolerance || (!window.author.is_empty() && email != window.author) {
            return None;
        }
        Some(Commit {
            sha: sha.to_string(),
            short_sha: short_sha.to_string(),
            subject: subject.to_string(),
            ids: cited(subject),
            author_email: email.to_string(),
            committed_ms,
        })
    };
    raw.split('\n').filter(|line| !jstext::trim(line).is_empty()).filter_map(commit).collect()
}

/// The shas this clone committed, cherry-picked or rebased itself in the window: HEAD's reflog records a made commit
/// apart from history that arrived by pull, fetch, checkout or merge.
pub fn made_locally(root: &str, since_ms: i64, skew_ms: i64, env: &Env) -> HashSet<String> {
    let format = format!("--pretty=%H{FIELD_SEP}%gd{FIELD_SEP}%gs");
    let raw = git(root, &["log", "-g", "--date=unix", &format, "-n", LOG_DEPTH, "HEAD"], env);
    let made_here = pattern!(r"^(?:commit\b|cherry-pick\b|[^\n\r\x{2028}\x{2029}]*\((?:pick|reword|squash|fixup|edit|continue)\))");
    let made = |line: &str| {
        let mut fields = line.split(FIELD_SEP);
        let (sha, selector, message) = (fields.next()?, fields.next().unwrap_or(""), fields.next().unwrap_or(""));
        let at = pattern!(r"@\{(\d+)\}").captures(selector)?[1].parse::<i64>().ok()?.checked_mul(MS_PER_SEC)?;
        (!sha.is_empty() && made_here.is_match(message) && at >= since_ms - skew_ms).then(|| sha.to_string())
    };
    raw.split('\n').filter_map(made).collect()
}

/// Without a reflog, "made here" cannot be told from "pulled in", and the filter stays off.
fn has_reflog(root: &str, env: &Env) -> bool {
    !jstext::trim(&git(root, &["reflog", "-n", "1", "HEAD"], env)).is_empty()
}

/// `commits_since` narrowed to real-work commits.
pub fn landed_since(root: &str, window: &Window, env: &Env) -> Vec<Commit> {
    let own = (window.own_only && has_reflog(root, env)).then(|| made_locally(root, window.since_ms, window.skew_ms, env));
    let mine = |c: &Commit| own.as_ref().is_none_or(|own| own.contains(&c.sha));
    commits_since(root, window, env).into_iter().filter(|c| mine(c) && is_real_work(root, c, env)).collect()
}

pub fn landed_this_turn(root: &str, turn_start_ms: i64, env: &Env) -> Vec<Commit> {
    landed_since(root, &Window { since_ms: turn_start_ms, skew_ms: TURN_SKEW_MS, author: "", own_only: true }, env)
}

fn has_remote(root: &str, env: &Env) -> bool {
    !jstext::trim(&git(root, &["remote"], env)).is_empty()
}

/// True when the repo has a remote and nothing is unpushed anywhere.
pub fn is_pushed(root: &str, env: &Env) -> bool {
    has_remote(root, env) && lists_none(root, &["log", "--branches", "--not", "--remotes", "--oneline"], env)
}

/// `PUSHED`, `NOT_PUSHED` or `LOCAL_ONLY` for one commit.
pub fn commit_state(root: &str, sha: &str, env: &Env) -> &'static str {
    if !has_remote(root, env) {
        return LOCAL_ONLY;
    }
    // Prints the sha only when no remote-tracking ref reaches it.
    if lists_none(root, &["rev-list", "-n", "1", sha, "--not", "--remotes"], env) {
        PUSHED
    } else {
        NOT_PUSHED
    }
}

/// Absolute paths of every initialized submodule, nested ones too.
pub fn submodules_of(root: &str, env: &Env) -> Vec<String> {
    let raw = git(root, &["config", "-f", ".gitmodules", "-z", "--get-regexp", r"^submodule\..*\.path$"], env);
    let mut found = Vec::new();
    for entry in raw.split('\0').filter(|entry| !entry.is_empty()) {
        let relative = &entry[entry.find('\n').map_or(0, |at| at + 1)..];
        let absolute = jspath::resolve(Style::native(), root, &[relative]);
        if relative.is_empty() || !std::path::Path::new(&jspath::join(Style::native(), &[&absolute, ".git"])).exists() {
            continue;
        }
        let nested = submodules_of(&absolute, env);
        found.push(absolute);
        found.extend(nested);
    }
    found
}
