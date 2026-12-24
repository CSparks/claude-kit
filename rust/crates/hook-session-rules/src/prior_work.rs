//! Earlier uncommitted work left in a checkout: untracked source files and stashes (hooks/lib/prior-work.mjs). Every
//! reader fails open, and names what it could not read. A submodule folder is read only when its git paths and config
//! pass. Starts several git processes; no file read answers these.

use std::path::Path;

use kit_base::exec::GIT_LIMIT_MS;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_shell::source_path::is_source_path;
use kit_store::frameworks::path_overlap::overlaps;

use crate::framework_drift::git_dir_check::GitPaths;
use crate::framework_drift::safe_git::{in_checkout, submodule_checkout};
use crate::git_answer::{ask, Answer};

const MINUTE_MS: f64 = 60_000.0;
const HOUR_MS: f64 = 60.0 * MINUTE_MS;
const DAY_MS: f64 = 24.0 * HOUR_MS;
const SECONDS_MS: f64 = 1000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Untracked {
    pub path: String,
    pub age_ms: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StashEntry {
    pub reference: String,
    pub subject: String,
    pub age_ms: f64,
    pub files: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub untracked: Vec<Untracked>,
    pub stashes: Vec<StashEntry>,
    /// Folders left unread, each with the reason.
    pub unread: Vec<String>,
}

pub struct Query<'a> {
    /// Repo-relative files or folders; empty or holding `*` takes every one.
    pub paths: &'a [String],
    pub min_age_ms: f64,
    pub now_ms: i64,
}

impl Query<'_> {
    fn touches(&self, files: &[String]) -> bool {
        self.paths.is_empty() || self.paths.iter().any(|p| p == "*") || overlaps(self.paths, files)
    }
}

/// "3d", "5h" or "12m".
pub fn format_age(ms: f64) -> String {
    if ms >= DAY_MS {
        format!("{}d", (ms / DAY_MS).floor())
    } else if ms >= HOUR_MS {
        format!("{}h", (ms / HOUR_MS).floor())
    } else {
        format!("{}m", (ms / MINUTE_MS).floor().max(0.0))
    }
}

const NOT_VERIFIED: &str = "its path leaves the tree or its git config is not verified";
const NO_ANSWER: &str = "git did not answer in time";

struct Repo {
    dir: String,
    prefix: String,
    /// The judged paths of a submodule; `None` for the checkout itself.
    checked: Option<GitPaths>,
}

impl Repo {
    fn label(&self) -> &str {
        self.prefix.strip_suffix('/').unwrap_or(".")
    }

    /// The output of one git here, `None` when it has none; a git that did not answer is noted in `unread`.
    fn read(&self, args: &[&str], env: &Env, unread: &mut Vec<String>) -> Option<String> {
        let answer = match &self.checked {
            Some(paths) => in_checkout(paths, args, env),
            None => ask(args, &self.dir, env, GIT_LIMIT_MS),
        };
        match answer {
            Answer::Read(out) => Some(out),
            Answer::Failed => None,
            Answer::Unread => {
                let line = format!("{}: {NO_ANSWER}", self.label());
                if !unread.contains(&line) {
                    unread.push(line);
                }
                None
            }
        }
    }
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The checkout and each submodule folder that holds a repository git may be run in.
fn repositories(tree: &str, env: &Env, unread: &mut Vec<String>) -> Vec<Repo> {
    let top = Repo { dir: tree.to_string(), prefix: String::new(), checked: None };
    let listed = top.read(&["config", "-f", ".gitmodules", "--get-regexp", r"^submodule\..*\.path$"], env, unread);
    let mut repos = vec![top];
    for line in listed.as_deref().unwrap_or("").split('\n') {
        let Some(sub) = jstext::trim(line).split(jstext::is_space).filter(|w| !w.is_empty()).nth(1) else { continue };
        let dir = join(&[tree, sub]);
        if !Path::new(&join(&[&dir, ".git"])).exists() {
            continue;
        }
        let prefix = format!("{}/", jspath::slashed(sub));
        match submodule_checkout(tree, sub) {
            Some(paths) => repos.push(Repo { dir, prefix, checked: Some(paths) }),
            None => unread.push(format!("{}: {NOT_VERIFIED}", jspath::slashed(sub))),
        }
    }
    repos
}

fn mtime_ms(path: &str) -> Option<f64> {
    std::fs::metadata(path).ok().map(|m| kit_base::stat_cache::mtime_ms(&m))
}

fn untracked_sources(repo: &Repo, query: &Query, env: &Env, unread: &mut Vec<String>) -> Vec<Untracked> {
    let Some(listed) = repo.read(&["ls-files", "--others", "--exclude-standard", "-z"], env, unread) else { return Vec::new() };
    listed
        .split('\0')
        .filter(|rel| !rel.is_empty())
        .map(jspath::slashed)
        .filter(|rel| is_source_path(rel, env))
        .filter_map(|rel| {
            let path = format!("{}{rel}", repo.prefix);
            if !query.touches(std::slice::from_ref(&path)) {
                return None;
            }
            let age_ms = query.now_ms as f64 - mtime_ms(&join(&[&repo.dir, &rel]))?;
            (age_ms >= query.min_age_ms).then_some(Untracked { path, age_ms })
        })
        .collect()
}

/// Tracked changes, then the untracked files the stash saved (its third parent).
fn stash_files(repo: &Repo, reference: &str, env: &Env, unread: &mut Vec<String>) -> Vec<String> {
    let tracked = repo.read(&["stash", "show", "--name-only", reference], env, unread);
    let untracked = repo.read(&["ls-tree", "-r", "--name-only", &format!("{reference}^3")], env, unread);
    [tracked, untracked]
        .iter()
        .flatten()
        .flat_map(|listed| listed.split('\n'))
        .map(|file| jspath::slashed(jstext::trim(file)))
        .filter(|file| !file.is_empty())
        .collect()
}

fn stashes_in(repo: &Repo, query: &Query, env: &Env, unread: &mut Vec<String>) -> Vec<StashEntry> {
    let Some(listed) = repo.read(&["stash", "list", "--format=%gd%x09%ct%x09%gs"], env, unread) else { return Vec::new() };
    listed
        .split('\n')
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let reference = fields.next().unwrap_or("");
            let seconds: f64 = fields.next()?.parse().ok()?;
            let subject = fields.next().unwrap_or("").to_string();
            let age_ms = query.now_ms as f64 - seconds * SECONDS_MS;
            if age_ms.is_nan() || age_ms < query.min_age_ms {
                return None;
            }
            let files: Vec<String> = stash_files(repo, reference, env, unread).into_iter().map(|f| format!("{}{f}", repo.prefix)).collect();
            if !query.touches(&files) {
                return None;
            }
            let reference = match repo.prefix.strip_suffix('/') {
                Some(folder) => format!("{folder} {reference}"),
                None => reference.to_string(),
            };
            Some(StashEntry { reference, subject, age_ms, files })
        })
        .collect()
}

pub fn prior_work(tree: &str, query: &Query, env: &Env) -> Found {
    let mut unread = Vec::new();
    let repos = repositories(tree, env, &mut unread);
    let mut found = Found::default();
    for repo in &repos {
        found.untracked.extend(untracked_sources(repo, query, env, &mut unread));
        found.stashes.extend(stashes_in(repo, query, env, &mut unread));
    }
    found.unread = unread;
    found
}

/// The printable lines, at most `max` of each kind (the JavaScript default is 8).
pub fn prior_work_lines(found: &Found, max: usize) -> Vec<String> {
    let more = |all: usize| (all > max).then(|| format!("  +{} more", all - max));
    let mut files: Vec<&Untracked> = found.untracked.iter().collect();
    files.sort_by(|a, b| b.age_ms.total_cmp(&a.age_ms));
    found
        .stashes
        .iter()
        .take(max)
        .map(|s| format!("  stash {} ({} old): {}", s.reference, format_age(s.age_ms), s.subject))
        .chain(more(found.stashes.len()))
        .chain(files.iter().take(max).map(|f| format!("  untracked {} ({} old)", f.path, format_age(f.age_ms))))
        .chain(more(found.untracked.len()))
        .chain(found.unread.iter().map(|folder| format!("  not read: {folder}")))
        .collect()
}
