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

/// `None` when git failed or ran out of time.
fn tried(root: &str, args: &[&str], env: &Env) -> Option<String> {
    let mut all = vec!["-C", root];
    all.extend_from_slice(args);
    let read = exec::git_try(&all, root, env);
    read.ok.then_some(read.out)
}

fn git(root: &str, args: &[&str], env: &Env) -> String {
    tried(root, args, env).unwrap_or_default()
}

/// True only when git answered and listed nothing: a read that fails proves no commit pushed.
fn lists_none(root: &str, args: &[&str], env: &Env) -> bool {
    tried(root, args, env).is_some_and(|out| jstext::trim(&out).is_empty())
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

/// A commit is real work when it touches a code file or cites an id. `None` when git failed.
fn is_real_work(root: &str, commit: &Commit, env: &Env) -> Option<bool> {
    if !commit.ids.is_empty() {
        return Some(true);
    }
    let files = tried(root, &["show", "--name-only", "--pretty=format:", &commit.sha], env)?;
    Some(files.split('\n').any(|file| CODE.contains(&file.rsplit('.').next().unwrap_or("").to_lowercase().as_str())))
}

/// False for a commit that changed only the `.ai` store. `sha` is usually "HEAD".
pub fn touches_project_files(root: &str, sha: &str, env: &Env) -> bool {
    git(root, &["show", "--name-only", "--format=", sha], env).split('\n').any(|name| !name.is_empty() && !name.starts_with(".ai/"))
}

/// Every commit committed at or after `since_ms - skew_ms`, newest first. The times are compared here, so the order of
/// the commits' dates does not matter.
pub fn commits_since(root: &str, window: &Window, env: &Env) -> Vec<Commit> {
    try_commits_since(root, window, env).unwrap_or_default()
}

fn try_commits_since(root: &str, window: &Window, env: &Env) -> Option<Vec<Commit>> {
    let format = format!("--pretty=%H{FIELD_SEP}%h{FIELD_SEP}%ct{FIELD_SEP}%ae{FIELD_SEP}%s");
    let raw = tried(root, &["log", &format, "-n", LOG_DEPTH], env)?;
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
    Some(raw.split('\n').filter(|line| !jstext::trim(line).is_empty()).filter_map(commit).collect())
}

/// The shas this clone committed, cherry-picked or rebased itself in the window: HEAD's reflog records a made commit
/// apart from history that arrived by pull, fetch, checkout or merge.
pub fn made_locally(root: &str, since_ms: i64, skew_ms: i64, env: &Env) -> HashSet<String> {
    try_made_locally(root, since_ms, skew_ms, env).unwrap_or_default()
}

fn try_made_locally(root: &str, since_ms: i64, skew_ms: i64, env: &Env) -> Option<HashSet<String>> {
    let format = format!("--pretty=%H{FIELD_SEP}%gd{FIELD_SEP}%gs");
    let raw = tried(root, &["log", "-g", "--date=unix", &format, "-n", LOG_DEPTH, "HEAD"], env)?;
    let made_here = pattern!(r"^(?:commit\b|cherry-pick\b|[^\n\r\x{2028}\x{2029}]*\((?:pick|reword|squash|fixup|edit|continue)\))");
    let made = |line: &str| {
        let mut fields = line.split(FIELD_SEP);
        let (sha, selector, message) = (fields.next()?, fields.next().unwrap_or(""), fields.next().unwrap_or(""));
        let at = pattern!(r"@\{(\d+)\}").captures(selector)?[1].parse::<i64>().ok()?.checked_mul(MS_PER_SEC)?;
        (!sha.is_empty() && made_here.is_match(message) && at >= since_ms - skew_ms).then(|| sha.to_string())
    };
    Some(raw.split('\n').filter_map(made).collect())
}

/// Without a reflog, "made here" cannot be told from "pulled in", and the filter stays off.
fn has_reflog(root: &str, env: &Env) -> Option<bool> {
    tried(root, &["reflog", "-n", "1", "HEAD"], env).map(|out| !jstext::trim(&out).is_empty())
}

/// The commits found, and whether every git call answered: with one that failed, commits may be missing.
fn find_landed(root: &str, window: &Window, env: &Env) -> (Vec<Commit>, bool) {
    let mut whole = true;
    let mut answered = |found: bool| whole &= found;
    let reflog = window.own_only.then(|| has_reflog(root, env));
    answered(reflog != Some(None));
    let own = (reflog == Some(Some(true))).then(|| try_made_locally(root, window.since_ms, window.skew_ms, env));
    answered(own != Some(None));
    let own = own.map(Option::unwrap_or_default);
    let listed = try_commits_since(root, window, env);
    answered(listed.is_some());
    let mut landed = listed.unwrap_or_default();
    landed.retain(|commit| {
        own.as_ref().is_none_or(|own| own.contains(&commit.sha)) && {
            let real = is_real_work(root, commit, env);
            answered(real.is_some());
            real == Some(true)
        }
    });
    (landed, whole)
}

/// `commits_since` narrowed to real-work commits.
pub fn landed_since(root: &str, window: &Window, env: &Env) -> Vec<Commit> {
    find_landed(root, window, env).0
}

fn this_turn(turn_start_ms: i64) -> Window<'static> {
    Window { since_ms: turn_start_ms, skew_ms: TURN_SKEW_MS, author: "", own_only: true }
}

pub fn landed_this_turn(root: &str, turn_start_ms: i64, env: &Env) -> Vec<Commit> {
    landed_since(root, &this_turn(turn_start_ms), env)
}

/// The same for a caller that keeps the answer: `None` when a git call failed.
pub fn all_landed_this_turn(root: &str, turn_start_ms: i64, env: &Env) -> Option<Vec<Commit>> {
    let (landed, whole) = find_landed(root, &this_turn(turn_start_ms), env);
    whole.then_some(landed)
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
