//! Earlier uncommitted work left in a checkout: untracked source files and stashes (hooks/lib/prior-work.mjs). Every
//! reader fails open. Starts several git processes; no file read answers these.

use std::path::Path;

use kit_base::exec::git_try;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_shell::source_path::is_source_path;
use kit_store::frameworks::path_overlap::overlaps;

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

struct Repo {
    dir: String,
    prefix: String,
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The checkout and each submodule folder that exists.
fn repositories(tree: &str, env: &Env) -> Vec<Repo> {
    let listed = git_try(&["config", "-f", ".gitmodules", "--get-regexp", r"^submodule\..*\.path$"], tree, env);
    let mut repos = vec![Repo { dir: tree.to_string(), prefix: String::new() }];
    if !listed.ok {
        return repos;
    }
    for line in listed.out.split('\n') {
        let Some(sub) = jstext::trim(line).split(jstext::is_space).filter(|w| !w.is_empty()).nth(1) else { continue };
        let dir = join(&[tree, sub]);
        if Path::new(&dir).exists() {
            repos.push(Repo { dir, prefix: format!("{}/", jspath::slashed(sub)) });
        }
    }
    repos
}

fn mtime_ms(path: &str) -> Option<f64> {
    std::fs::metadata(path).ok().map(|m| kit_base::stat_cache::mtime_ms(&m))
}

fn untracked_sources(repo: &Repo, query: &Query, env: &Env) -> Vec<Untracked> {
    let listed = git_try(&["ls-files", "--others", "--exclude-standard", "-z"], &repo.dir, env);
    if !listed.ok {
        return Vec::new();
    }
    listed
        .out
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
fn stash_files(dir: &str, reference: &str, env: &Env) -> Vec<String> {
    let tracked = git_try(&["stash", "show", "--name-only", reference], dir, env);
    let untracked = git_try(&["ls-tree", "-r", "--name-only", &format!("{reference}^3")], dir, env);
    [tracked, untracked]
        .iter()
        .filter(|listed| listed.ok)
        .flat_map(|listed| listed.out.split('\n'))
        .map(|file| jspath::slashed(jstext::trim(file)))
        .filter(|file| !file.is_empty())
        .collect()
}

fn stashes_in(repo: &Repo, query: &Query, env: &Env) -> Vec<StashEntry> {
    let listed = git_try(&["stash", "list", "--format=%gd%x09%ct%x09%gs"], &repo.dir, env);
    if !listed.ok {
        return Vec::new();
    }
    listed
        .out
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
            let files: Vec<String> = stash_files(&repo.dir, reference, env).into_iter().map(|f| format!("{}{f}", repo.prefix)).collect();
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
    let repos = repositories(tree, env);
    Found {
        untracked: repos.iter().flat_map(|repo| untracked_sources(repo, query, env)).collect(),
        stashes: repos.iter().flat_map(|repo| stashes_in(repo, query, env)).collect(),
    }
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
        .collect()
}
