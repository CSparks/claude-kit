//! Which commits count as landed work, and where each stands (hooks/lib/landed-commits.mjs). Two git calls answer for a
//! repo: its newest commits with their files, and what no remote has. Each answer is kept while the refs stay the same and
//! is shared by the hooks of an event, so the next stop asks nothing. After a commit or a push only the new commits are read.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use hook_file_rules::git_refs::{files_answer, git_dirs, GitDirs};
use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::repo_fs::head_commit;
use kit_base::{exec, jstext, Env};

use crate::js::regex;
use crate::reflog::made_since;

pub const TURN_SKEW_MS: i64 = 1500;
const MS_PER_SEC: i64 = 1000;
const LOG_DEPTH: usize = 50;
const MOST_REPOS: usize = 64;
const RECORD_START: char = '\x1e';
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    /// The ticket and decision ids the subject cites, each once.
    pub ids: Vec<String>,
    pub author_email: String,
    /// The shas of its parents, a space between two.
    pub parents: String,
    pub committed_ms: i64,
    /// The whole message, the subject included.
    pub message: String,
    /// The paths it changed, a renamed file under both names; of a merge, those it changed against every parent.
    pub files: Vec<String>,
}

impl Commit {
    /// It touches a code file or cites an id.
    fn is_real_work(&self) -> bool {
        let code = |file: &String| CODE.contains(&file.rsplit('.').next().unwrap_or("").to_lowercase().as_str());
        !self.ids.is_empty() || self.files.iter().any(code)
    }

    /// False for a commit that changed only the `.ai` store.
    pub fn touches_project_files(&self) -> bool {
        self.files.iter().any(|name| !name.starts_with(".ai/"))
    }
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

/// The git folders of `root`, `None` where only git can say what the refs are.
fn readable(root: &str, env: &Env) -> Option<GitDirs> {
    git_dirs(root).filter(|dirs| files_answer(env) && !dirs.refs_need_git())
}

/// Git's last answer for each repo, with the state of the refs it was asked at.
type Answers<T> = Mutex<HashMap<String, (u64, Arc<T>)>>;

/// The answer kept for the refs as they are, else what `ask` gives, which is told the last one. A failure is not kept.
fn kept<T: Send + Sync + 'static>(
    answers: &Answers<T>,
    kind: &'static str,
    root: &str,
    env: &Env,
    ask: impl FnOnce(&Env, Option<&T>) -> Option<T>,
) -> Option<Arc<T>> {
    env.once(kind, root, |env| {
        let state = readable(root, env).map(|dirs| dirs.state());
        let answers = || answers.lock().unwrap_or_else(PoisonError::into_inner);
        let last = answers().get(root).cloned();
        if let Some((then, answer)) = &last {
            if Some(*then) == state {
                return Some(Arc::clone(answer));
            }
        }
        let answer = Arc::new(ask(env, last.as_ref().map(|(_, answer)| answer.as_ref()))?);
        if let Some(state) = state {
            let mut answers = answers();
            if answers.len() >= MOST_REPOS {
                answers.clear();
            }
            answers.insert(root.to_string(), (state, Arc::clone(&answer)));
        }
        Some(answer)
    })
}

fn cited(subject: &str) -> Vec<String> {
    static CITE: LazyLock<::regex::Regex> = LazyLock::new(|| regex(ID_CITE_SRC));
    let mut ids: Vec<String> = Vec::new();
    for found in CITE.find_iter(subject) {
        if !ids.iter().any(|id| id == found.as_str()) {
            ids.push(found.as_str().to_string());
        }
    }
    ids
}

fn commit_of(record: &str) -> Option<Commit> {
    let mut fields = record.splitn(7, FIELD_SEP);
    let mut next = || fields.next();
    let (sha, short_sha, time, email, parents, subject) = (next()?, next()?, next()?, next()?, next()?, next()?);
    let (message, files) = next()?.rsplit_once(FIELD_SEP)?;
    Some(Commit {
        sha: sha.to_string(),
        short_sha: short_sha.to_string(),
        subject: subject.to_string(),
        ids: cited(subject),
        author_email: email.to_string(),
        parents: parents.to_string(),
        committed_ms: time.parse::<i64>().ok()?.checked_mul(MS_PER_SEC)?,
        message: message.to_string(),
        files: files.lines().filter(|file| !file.is_empty()).map(str::to_string).collect(),
    })
}

/// The newest commits of `which`, with their files: git compares every one of them with its parents.
fn read_commits(root: &str, which: &[&str], env: &Env) -> Option<Vec<Commit>> {
    let fields = ["%H", "%h", "%ct", "%ae", "%P", "%s", "%B", ""].join(&FIELD_SEP.to_string());
    let format = format!("--pretty=format:{RECORD_START}{fields}");
    let depth = LOG_DEPTH.to_string();
    let mut args = vec!["log", "--cc", "--no-renames", "--name-only", &format, "-n", &depth];
    args.extend_from_slice(which);
    Some(tried(root, &args, env)?.split(RECORD_START).filter_map(commit_of).collect())
}

/// `last` with what was committed on top of it since, `None` unless that is one line of commits. A commit never changes, so
/// `last` is right as it stands, and git compares only the new ones.
fn grown(root: &str, last: &[Commit], env: &Env) -> Option<Vec<Commit>> {
    let tip = &last.first()?.sha;
    if head_commit(root) == *tip {
        return Some(last.to_vec());
    }
    let mut all = read_commits(root, &["HEAD", &format!("^{tip}")], env)?;
    let below = all.iter().skip(1).map(|commit| &commit.sha).chain([tip]);
    if all.is_empty() || !all.iter().zip(below).all(|(commit, below)| commit.parents == *below) {
        return None;
    }
    all.extend_from_slice(last);
    all.truncate(LOG_DEPTH);
    Some(all)
}

/// HEAD's newest commits, newest first. `None` when git failed.
pub fn newest(root: &str, env: &Env) -> Option<Arc<Vec<Commit>>> {
    static ANSWERS: LazyLock<Answers<Vec<Commit>>> = LazyLock::new(Mutex::default);
    kept(&ANSWERS, "newest-commits", root, env, |env, last| {
        last.and_then(|last| grown(root, last, env)).or_else(|| read_commits(root, &[], env))
    })
}

/// Every commit committed at or after `since_ms - skew_ms`, newest first. The times are compared here, so the order of
/// the commits' dates does not matter.
pub fn commits_since(root: &str, window: &Window, env: &Env) -> Vec<Commit> {
    try_commits_since(root, window, env).unwrap_or_default()
}

fn try_commits_since(root: &str, window: &Window, env: &Env) -> Option<Vec<Commit>> {
    let inside = |commit: &&Commit| {
        commit.committed_ms >= window.since_ms - window.skew_ms && (window.author.is_empty() || commit.author_email == window.author)
    };
    Some(newest(root, env)?.iter().filter(inside).cloned().collect())
}

/// `None` when git failed, so commits may be missing.
fn find_landed(root: &str, window: &Window, env: &Env) -> Option<Vec<Commit>> {
    // Without a reflog, "made here" cannot be told from "pulled in", and the filter stays off.
    let own = window.own_only.then(|| made_since(root, window.since_ms - window.skew_ms)).flatten();
    if own.as_ref().is_some_and(HashMap::is_empty) {
        return Some(Vec::new());
    }
    let mut landed = try_commits_since(root, window, env)?;
    landed.retain(|commit| own.as_ref().is_none_or(|own| own.contains_key(&commit.sha)) && commit.is_real_work());
    Some(landed)
}

/// `commits_since` narrowed to real-work commits.
pub fn landed_since(root: &str, window: &Window, env: &Env) -> Vec<Commit> {
    find_landed(root, window, env).unwrap_or_default()
}

pub fn landed_this_turn(root: &str, turn_start_ms: i64, env: &Env) -> Vec<Commit> {
    all_landed_this_turn(root, turn_start_ms, env).unwrap_or_default()
}

/// The same for a caller that keeps the answer: `None` when a git call failed.
pub fn all_landed_this_turn(root: &str, turn_start_ms: i64, env: &Env) -> Option<Vec<Commit>> {
    find_landed(root, &Window { since_ms: turn_start_ms, skew_ms: TURN_SKEW_MS, author: "", own_only: true }, env)
}

/// What a push would send.
struct Unpushed {
    has_remote: bool,
    /// The commits of HEAD and every branch that no remote-tracking ref reaches.
    shas: HashSet<String>,
}

/// `None` when git failed: that proves no commit pushed.
fn unpushed(root: &str, env: &Env) -> Option<Arc<Unpushed>> {
    static ANSWERS: LazyLock<Answers<Unpushed>> = LazyLock::new(Mutex::default);
    kept(&ANSWERS, "unpushed-commits", root, env, |env, _| {
        // Git is asked where the repo's own config names no remote: another file may.
        let named = readable(root, env).is_some_and(|dirs| dirs.names_a_remote());
        if !named && jstext::trim(&tried(root, &["remote"], env)?).is_empty() {
            return Some(Unpushed { has_remote: false, shas: HashSet::new() });
        }
        let listed = tried(root, &["rev-list", "--branches", "HEAD", "--not", "--remotes"], env)?;
        Some(Unpushed { has_remote: true, shas: listed.lines().map(str::to_string).collect() })
    })
}

/// HEAD's newest commits that a push would send. `None` when git failed.
pub fn newest_unpushed(root: &str, env: &Env) -> Option<Vec<Commit>> {
    let unpushed = unpushed(root, env)?;
    if unpushed.shas.is_empty() {
        return Some(Vec::new());
    }
    Some(newest(root, env)?.iter().filter(|commit| unpushed.shas.contains(&commit.sha)).cloned().collect())
}

/// True when the repo has a remote and nothing is unpushed anywhere.
pub fn is_pushed(root: &str, env: &Env) -> bool {
    unpushed(root, env).is_some_and(|unpushed| unpushed.has_remote && unpushed.shas.is_empty())
}

/// `PUSHED`, `NOT_PUSHED` or `LOCAL_ONLY` for a commit of HEAD or a branch.
pub fn commit_state(root: &str, sha: &str, env: &Env) -> &'static str {
    match unpushed(root, env) {
        Some(unpushed) if !unpushed.has_remote => LOCAL_ONLY,
        Some(unpushed) if !unpushed.shas.contains(sha) => PUSHED,
        _ => NOT_PUSHED,
    }
}

/// Absolute paths of every checked-out submodule, nested ones too, as `.gitmodules` names them.
pub fn submodules_of(root: &str) -> Vec<String> {
    let style = Style::native();
    let text = std::fs::read(jspath::join(style, &[root, ".gitmodules"])).unwrap_or_default();
    let mut found = Vec::new();
    for line in String::from_utf8_lossy(&text).lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let folder = jspath::resolve(style, root, &[jstext::trim(value).trim_matches('"')]);
        // Only a folder further down, so a path that leads back up ends the walk.
        let below = folder.len() > root.len() && !jspath::relative(style, root, &folder).starts_with("..");
        if jstext::trim(key).eq_ignore_ascii_case("path") && below && Path::new(&jspath::join(style, &[&folder, ".git"])).exists() {
            let nested = submodules_of(&folder);
            found.push(folder);
            found.extend(nested);
        }
    }
    found
}
