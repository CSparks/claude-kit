//! What can be learned of a repo from its folders alone, with no git process.

use std::fs;

use crate::env::Env;
use crate::jspath::{self, Style};
use crate::jstext;
use crate::local_files::{self, is_dir, metadata, stays_local};
use crate::local_path::LocalPath;

/// What sends git elsewhere than the folders say.
pub(crate) const GIT_ENV: &[&str] = &["GIT_DIR", "GIT_WORK_TREE", "GIT_CEILING_DIRECTORIES", "GIT_COMMON_DIR"];

fn read(file: &str) -> String {
    local_files::read(file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn resolve(base: &str, to: &str) -> String {
    jspath::resolve(Style::native(), base, &[to])
}

fn gitdir_target(text: &str) -> Option<&str> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with("gitdir:") {
            let value = text[at + "gitdir:".len()..].trim_start_matches(jstext::is_space);
            let end = value.find(['\n', '\r']).unwrap_or(value.len());
            let target = value[..end].trim_end_matches(jstext::is_space);
            if !target.is_empty() {
                return Some(target);
            }
        }
        at += line.len();
    }
    None
}

/// The folder holding the objects and refs of `git_dir`: the one its `commondir` names (a linked work tree), else itself.
fn common_dir_of(git_dir: &str) -> String {
    let shared = jstext::trim(&read(&join(&[git_dir, "commondir"]))).to_string();
    if shared.is_empty() { git_dir.to_string() } else { resolve(git_dir, &shared) }
}

/// The common git directory of the work tree `top`, the one its linked checkouts share, as `git rev-parse
/// --git-common-dir` names it; `None` when only git can tell.
pub fn common_git_dir(top: &str, env: &Env) -> Option<String> {
    if GIT_ENV.iter().any(|name| env.non_empty(name).is_some()) {
        return None;
    }
    git_dir_of(top).map(|git_dir| jspath::slashed(&common_dir_of(&git_dir)))
}

/// True for a `HEAD` git accepts: a link or `ref:` into `refs/`, or an object name.
fn is_head(file: &str) -> bool {
    let Some(here) = LocalPath::full(file) else { return false };
    if here.symlink_metadata().is_ok_and(|found| found.file_type().is_symlink()) {
        return fs::read_link(file).is_ok_and(|target| jspath::slashed(&target.to_string_lossy()).starts_with("refs/"));
    }
    let text = read(file);
    match text.strip_prefix("ref:") {
        Some(reference) => reference.trim_start().starts_with("refs/"),
        None => text.len() >= 40 && text.bytes().take(40).all(|b| b.is_ascii_hexdigit()),
    }
}

/// What git asks of a git directory: a valid `HEAD`, and `objects` and `refs` folders.
fn is_git_dir(dir: &str) -> bool {
    let common = common_dir_of(dir);
    is_head(&join(&[dir, "HEAD"])) && ["objects", "refs"].iter().all(|name| is_dir(&join(&[&common, name])))
}

/// The git directory of the work tree `top`: its `.git` folder, or the folder a `.git` file points at.
fn git_dir_of(top: &str) -> Option<String> {
    let marker = join(&[top, ".git"]);
    let dir = if metadata(&marker).ok()?.is_dir() { marker } else { resolve(top, gitdir_target(&read(&marker))?) };
    is_git_dir(&dir).then_some(dir)
}

/// Whether `.git` of the folder `top` is there, wherever it leads.
fn has_marker(top: &str) -> bool {
    LocalPath::full(&join(&[top, ".git"])).is_some_and(|marker| marker.symlink_metadata().is_ok())
}

/// Whether what stands for a git directory leads off the local drives, a `.git` or what `GIT_DIR` names: by a link, by the
/// folder a file names or by `commondir`.
pub(crate) fn leads_away(git_dir: &str) -> bool {
    if !stays_local(git_dir) {
        return true;
    }
    let beside = jspath::dirname(Style::native(), git_dir);
    let dir = if is_dir(git_dir) { Some(git_dir.to_string()) } else { gitdir_target(&read(git_dir)).map(|target| resolve(&beside, target)) };
    dir.is_some_and(|dir| !stays_local(&dir) || !stays_local(&common_dir_of(&dir)))
}

fn points_away(top: &str) -> bool {
    leads_away(&join(&[top, ".git"]))
}

/// What holds a folder, as far as the folders themselves tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holder {
    /// A work tree whose git directory is one git accepts and lies on a local drive, as does the one it shares.
    Repo { top: String },
    Nothing,
    /// A folder that is not there or lies elsewhere, a git directory itself, a `.git` that is broken or leads away.
    Refused,
}

/// True for a folder that is itself laid out as a git directory, a bare repository among them, wherever its shared part is.
fn is_bare(dir: &str) -> bool {
    is_head(&join(&[dir, "HEAD"])) && (is_git_dir(dir) || !stays_local(&common_dir_of(dir)))
}

/// The repository that holds the folder `dir`. A `.git` folder git does not accept is passed over, as git passes it over.
pub fn holder_of(dir: &str) -> Holder {
    let Some(mut at) = jspath::realpath(dir).filter(|real| is_dir(real)) else { return Holder::Refused };
    loop {
        if has_marker(&at) {
            if git_dir_of(&at).is_some() {
                return Holder::Repo { top: jspath::slashed(&at) };
            }
            if points_away(&at) || !is_dir(&join(&[&at, ".git"])) {
                return Holder::Refused;
            }
        }
        if is_bare(&at) {
            return Holder::Refused;
        }
        let parent = jspath::dirname(Style::native(), &at);
        if parent == at {
            return Holder::Nothing;
        }
        at = parent;
    }
}

fn inside_git_dir(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| part.eq_ignore_ascii_case(".git"))
}

/// The work tree holding `dir` as `git rev-parse --show-toplevel` prints it, `Some("")` when none or when its `.git` leads
/// off the local drives, `None` when only git can tell (`GIT_DIR` and friends, a folder inside `.git`, a broken `.git`).
pub fn repo_top(dir: &str, env: &Env) -> Option<String> {
    if GIT_ENV.iter().any(|name| env.non_empty(name).is_some()) {
        return None;
    }
    let Some(mut at) = jspath::realpath(dir).filter(|real| is_dir(real)) else {
        return Some(String::new());
    };
    if inside_git_dir(&at) {
        return None;
    }
    loop {
        if has_marker(&at) {
            let top = git_dir_of(&at).map(|_| jspath::slashed(&at));
            return top.or_else(|| points_away(&at).then(String::new));
        }
        let parent = jspath::dirname(Style::native(), &at);
        if parent == at {
            return Some(String::new());
        }
        at = parent;
    }
}

fn is_sha(text: &str) -> bool {
    text.len() >= 40 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn head_text(top: &str) -> String {
    let Some(git_dir) = git_dir_of(top) else { return String::new() };
    let head = jstext::trim(&read(&join(&[&git_dir, "HEAD"]))).to_string();
    let Some(reference) = head.strip_prefix("ref: ") else { return head };
    let refs_dir = common_dir_of(&git_dir);
    let loose = jstext::trim(&read(&join(&[&refs_dir, reference]))).to_string();
    if !loose.is_empty() {
        return loose;
    }
    let suffix = format!(" {reference}");
    read(&join(&[&refs_dir, "packed-refs"]))
        .split('\n')
        .find(|line| jstext::trim(line).ends_with(&suffix))
        .map(|line| line.split(' ').next().unwrap_or("").to_string())
        .unwrap_or_default()
}

/// The sha HEAD points at, "" when it cannot be read or the repo has no commit.
pub fn head_commit(top: &str) -> String {
    let sha = head_text(top);
    if is_sha(&sha) { sha } else { String::new() }
}

/// The index file of the work tree `top`; it is not there before the first `git add`.
pub fn index_file(top: &str) -> Option<String> {
    git_dir_of(top).map(|git_dir| join(&[&git_dir, "index"]))
}

/// The ignore file of the work tree `top` that is no part of it; it need not exist.
pub fn exclude_file(top: &str) -> Option<String> {
    git_dir_of(top).map(|git_dir| join(&[&common_dir_of(&git_dir), "info", "exclude"]))
}

/// The branch HEAD is on, as `git branch --show-current` prints it: "" when detached or unreadable.
pub fn branch(top: &str) -> String {
    let Some(git_dir) = git_dir_of(top) else { return String::new() };
    let head = read(&join(&[&git_dir, "HEAD"]));
    jstext::trim(&head).strip_prefix("ref: refs/heads/").unwrap_or("").to_string()
}
