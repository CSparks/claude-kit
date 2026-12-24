//! The git directory, common directory and work tree git will use for a checkout, read the way git reads them and
//! refused on any doubt (framework-drift/git-dir-check.mjs).

use std::fs;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext;

const GITDIR_PREFIX: &str = "gitdir: ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitPaths {
    pub git_dir: String,
    pub common_dir: String,
    pub work_tree: String,
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The real path, else the path resolved. `path` is absolute.
fn real(path: &str) -> String {
    jspath::realpath(path).unwrap_or_else(|| jspath::normalize(Style::native(), path))
}

/// The target of a pointer file's text: `prefix` at offset 0, the rest one line with no edge whitespace.
pub fn read_git_pointer(text: &str, prefix: &str) -> Option<String> {
    let target = text.strip_prefix(prefix)?.trim_end_matches(['\r', '\n']);
    let edged = target.starts_with(jstext::is_space) || target.ends_with(jstext::is_space);
    (!target.is_empty() && !target.contains(['\r', '\n']) && !edged).then(|| target.to_string())
}

/// A `.git` pointer file is followed only to a target inside `bound`.
fn git_dir_of(path: &str, bound: &str) -> Option<String> {
    let dot_git = join(&[path, ".git"]);
    let kind = fs::symlink_metadata(&dot_git).ok()?;
    if kind.file_type().is_symlink() {
        return None;
    }
    if Path::new(&dot_git).is_dir() {
        return Some(real(&dot_git));
    }
    let text = String::from_utf8_lossy(&fs::read(&dot_git).ok()?).into_owned();
    let target = read_git_pointer(&text, GITDIR_PREFIX)?;
    let style = Style::native();
    let git_dir = real(&if jspath::is_absolute(style, &target) { target } else { jspath::resolve(style, path, &[&target]) });
    let bound = format!("{}{}", real(bound), style.sep());
    git_dir.starts_with(&bound).then_some(git_dir)
}

fn common_dir_of(git_dir: &str) -> Option<String> {
    let file = join(&[git_dir, "commondir"]);
    if !Path::new(&file).exists() {
        return Some(git_dir.to_string());
    }
    let target = read_git_pointer(&String::from_utf8_lossy(&fs::read(&file).ok()?), "")?;
    Some(real(&jspath::resolve(Style::native(), git_dir, &[&target])))
}

/// `None` when the checkout cannot be verified. `path` is absolute.
pub fn git_paths(path: &str) -> Option<GitPaths> {
    git_paths_within(path, &jspath::dirname(Style::native(), path))
}

/// `git_paths` for a folder whose git directory may sit anywhere inside `bound`: a nested submodule keeps it under
/// the superproject.
pub fn git_paths_within(path: &str, bound: &str) -> Option<GitPaths> {
    let git_dir = git_dir_of(path, bound)?;
    let common_dir = common_dir_of(&git_dir)?;
    let whole = Path::new(&join(&[&git_dir, "HEAD"])).is_file()
        && Path::new(&join(&[&common_dir, "objects"])).is_dir()
        && Path::new(&join(&[&common_dir, "refs"])).is_dir();
    whole.then(|| GitPaths { git_dir, common_dir, work_tree: real(path) })
}
