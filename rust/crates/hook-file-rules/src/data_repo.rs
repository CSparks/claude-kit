//! The shared workflow-data repo (hooks/data-repo.mjs): `claude-kit-data` holds every adopted project's `.ai` under
//! `projects/<name>/`. `git add -A` there is tree-wide whatever the cwd, so a write path names its project's subtree.

use std::fs;

use kit_base::exec::{git, git_try};
use kit_base::jspath::{basename, join, Style};
use kit_base::{jstext, Env};

use crate::git_refs::{files_answer, git_dirs};
use crate::pattern::{lazy, slashed};

pub const DATA_PROJECTS_DIR: &str = "projects";

/// By remote or folder name, else by layout (a `projects/` folder holding at least one subfolder).
pub fn is_data_repo(root: &str, env: &Env) -> bool {
    if root.is_empty() {
        return false;
    }
    let named = lazy!(r"(?i-u:claude-kit-data)");
    // The config names the remotes; git is asked only when the environment points it elsewhere.
    let remote = || match git_dirs(root).filter(|_| files_answer(env)) {
        Some(dirs) => dirs.remote_urls().iter().any(|url| named.is_match(url)),
        None => !files_answer(env) && named.is_match(&git(&["-C", root, "remote", "-v"], root, env)),
    };
    if named.is_match(basename(Style::native(), root)) || remote() {
        return true;
    }
    fs::read_dir(join(Style::native(), &[root, DATA_PROJECTS_DIR]))
        .is_ok_and(|entries| entries.flatten().any(|e| e.file_type().is_ok_and(|t| t.is_dir())))
}

/// The distinct `projects/<name>` names a set of repo-relative paths spans, in first-seen order.
pub fn data_projects_spanned<S: AsRef<str>>(paths: &[S]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for path in paths {
        if let Some(found) = lazy!(r"^projects/([^/]+)/").captures(&slashed(path.as_ref())) {
            let name = found[1].to_string();
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// The `projects/<name>` pathspec the store of `proj_root` occupies inside the data repo, asked of git inside the
/// mount; empty when the layout is another. `Err` when git cannot answer.
pub fn data_project_pathspec(proj_root: &str, env: &Env) -> Result<String, String> {
    let found = git_try(&["rev-parse", "--show-prefix"], &join(Style::native(), &[proj_root, ".ai"]), env);
    if !found.ok {
        return Err(found.out);
    }
    let rel = jstext::trim(&found.out).trim_end_matches('/');
    Ok(if lazy!(r"^projects/[^/]+$").is_match(rel) { rel.to_string() } else { String::new() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn a_path_set_names_its_projects_once() {
        let paths = ["projects\\a\\x.md", "projects/b/y", "projects/a/z", "projects/loose", "other/c/d"];
        assert_eq!(data_projects_spanned(&paths), ["a", "b"]);
    }

    #[test]
    fn layout_marks_a_data_repo() {
        let temp = TempDir::new("data-repo");
        let env = Env::default();
        assert!(!is_data_repo("", &env));
        assert!(!is_data_repo(&temp.path(""), &env));
        temp.write("projects/one/config.yml", "key: X\n");
        assert!(is_data_repo(&temp.path(""), &env));
    }
}
