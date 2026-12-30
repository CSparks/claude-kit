//! The git directory, common directory and work tree git will use for a checkout, read the way git reads them and
//! refused on any doubt (framework-drift/git-dir-check.mjs).

use std::io::ErrorKind;

use kit_base::jspath::{self, Style};
use kit_base::local_path::LocalPath;
use kit_base::{jstext, local_files};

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
    let kind = LocalPath::full(&dot_git)?.symlink_metadata().ok()?;
    if kind.file_type().is_symlink() {
        return None;
    }
    if local_files::is_dir(&dot_git) {
        return Some(real(&dot_git));
    }
    let text = String::from_utf8_lossy(&local_files::read(&dot_git).ok()?).into_owned();
    let target = read_git_pointer(&text, GITDIR_PREFIX)?;
    let style = Style::native();
    let git_dir = real(&if jspath::is_absolute(style, &target) { target } else { jspath::resolve(style, path, &[&target]) });
    let bound = format!("{}{}", real(bound), style.sep());
    git_dir.starts_with(&bound).then_some(git_dir)
}

fn common_dir_of(git_dir: &str) -> Option<String> {
    let file = join(&[git_dir, "commondir"]);
    let bytes = match local_files::read(&file) {
        Err(why) if why.kind() == ErrorKind::NotFound => return Some(git_dir.to_string()),
        read => read.ok()?,
    };
    let target = read_git_pointer(&String::from_utf8_lossy(&bytes), "")?;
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
    let whole = local_files::is_file(&join(&[&git_dir, "HEAD"]))
        && local_files::is_dir(&join(&[&common_dir, "objects"]))
        && local_files::is_dir(&join(&[&common_dir, "refs"]));
    whole.then(|| GitPaths { git_dir, common_dir, work_tree: real(path) })
}
