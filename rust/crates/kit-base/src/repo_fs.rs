//! What can be learned of a repo from its folders alone, with no git process.

use std::fs;
use std::path::Path;

use crate::env::Env;
use crate::jspath::{self, Style};
use crate::jstext;

const GIT_ENV: &[&str] = &["GIT_DIR", "GIT_WORK_TREE", "GIT_CEILING_DIRECTORIES", "GIT_COMMON_DIR"];

fn read(file: &str) -> String {
    fs::read(file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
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

/// The git directory of the work tree `top`: its `.git` folder, or the folder a `.git` file points at.
fn git_dir_of(top: &str) -> Option<String> {
    let marker = join(&[top, ".git"]);
    if fs::metadata(&marker).ok()?.is_dir() {
        return Path::new(&join(&[&marker, "HEAD"])).exists().then_some(marker);
    }
    let dir = resolve(top, gitdir_target(&read(&marker))?);
    Path::new(&join(&[&dir, "HEAD"])).exists().then_some(dir)
}

fn inside_git_dir(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| part.eq_ignore_ascii_case(".git"))
}

/// The work tree holding `dir` as `git rev-parse --show-toplevel` prints it, `Some("")` when none, `None` when only
/// git can tell (`GIT_DIR` and friends, a folder inside `.git`, a broken `.git`).
pub fn repo_top(dir: &str, env: &Env) -> Option<String> {
    if GIT_ENV.iter().any(|name| env.non_empty(name).is_some()) {
        return None;
    }
    let Some(mut at) = jspath::realpath(dir).filter(|real| Path::new(real).is_dir()) else {
        return Some(String::new());
    };
    if inside_git_dir(&at) {
        return None;
    }
    loop {
        if Path::new(&join(&[&at, ".git"])).exists() {
            return git_dir_of(&at).map(|_| jspath::slashed(&at));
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
    let shared = jstext::trim(&read(&join(&[&git_dir, "commondir"]))).to_string();
    let refs_dir = if shared.is_empty() { git_dir } else { resolve(&git_dir, &shared) };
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
