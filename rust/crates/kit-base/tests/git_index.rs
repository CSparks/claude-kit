//! The index read from its file against `git ls-files`.

mod common;

use common::{git, init_repo, Scratch};
use kit_base::git_index::tracked_paths;
use kit_base::repo_fs::index_file;

/// The paths of the repo's index, one a line; `None` when it is left to git.
fn read(repo: &str) -> Option<String> {
    let bytes = std::fs::read(index_file(repo).expect("a repo")).expect("an index");
    let paths = tracked_paths(&bytes)?;
    Some(paths.iter().map(|path| String::from_utf8_lossy(path)).collect::<Vec<_>>().join("\n"))
}

#[test]
fn the_tracked_paths_are_what_git_lists() {
    let scratch = Scratch::new();
    let repo = scratch.folder("repo");
    init_repo(&repo);
    // Every length modulo eight, so each padding is met.
    for length in 1..=17 {
        scratch.write(&format!("repo/deep/{}", "n".repeat(length)), "x");
    }
    scratch.write("repo/Cargo.toml", "");
    git(&repo, &["add", "-A"]);
    let listed = || git(&repo, &["-c", "core.quotepath=off", "ls-files"]);
    assert_eq!(read(&repo), Some(listed()));
    git(&repo, &["commit", "-q", "-m", "a cached tree joins the index"]);
    scratch.write("repo/later/Cargo.toml", "");
    git(&repo, &["update-index", "--untracked-cache"]);
    git(&repo, &["status"]);
    assert_eq!(read(&repo), Some(listed()), "an untracked file is not listed");
    git(&repo, &["add", "-N", "later"]);
    assert_eq!(read(&repo), Some(listed()), "entries with longer flags");
    assert!(listed().ends_with("later/Cargo.toml"));
}

#[test]
fn an_index_of_another_form_is_left_to_git() {
    let scratch = Scratch::new();
    let repo = scratch.folder("repo");
    init_repo(&repo);
    scratch.write("repo/a.txt", "x");
    git(&repo, &["add", "-A"]);
    let plain = std::fs::read(index_file(&repo).expect("a repo")).expect("an index");
    assert!(tracked_paths(&plain).is_some());
    for cut in 0..plain.len() {
        assert_eq!(tracked_paths(&plain[..cut]), None, "cut at {cut}");
    }
    git(&repo, &["update-index", "--index-version", "4"]);
    assert_eq!(read(&repo), None);
    git(&repo, &["update-index", "--index-version", "2"]);
    git(&repo, &["update-index", "--split-index"]);
    assert_eq!(read(&repo), None);

    let other = scratch.folder("sha256");
    git(&other, &["init", "-q", "--object-format=sha256"]);
    scratch.write("sha256/a.txt", "x");
    git(&other, &["add", "-A"]);
    assert_eq!(read(&other), None);
}
