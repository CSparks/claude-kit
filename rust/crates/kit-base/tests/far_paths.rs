//! A folder on another machine belongs to no repo, store or project: nothing there is asked, and git is not started in it.

mod common;

use std::time::{Duration, Instant};

use common::{git, init_repo, Scratch};
use kit_base::repo_fs::repo_top;
use kit_base::{paths, Env};

const FAR: &str = "//kit-no-such-host.invalid/share";
/// Asking for a host that does not exist takes seconds.
const NOTHING_ASKED: Duration = Duration::from_millis(1500);

#[test]
fn a_folder_of_another_machine_belongs_to_nothing() {
    let mut sent_elsewhere = Env::from_process();
    sent_elsewhere.set("GIT_CEILING_DIRECTORIES", "none");
    let start = Instant::now();
    for far in [FAR.to_string(), format!("{FAR}/a/b"), r"\\kit-no-such-host.invalid\share\a".to_string(), format!(r"\\?\UNC\{}\a", &FAR[2..])] {
        for env in [Env::from_process(), sent_elsewhere.clone()] {
            let file = format!("{far}/x.rs");
            assert_eq!((paths::git_root(&far, &env), paths::git_root_of_file(&file, &env)), (String::new(), String::new()), "{far}");
            assert!(paths::git_root_of_file_checked(&file, &env).is_err(), "it cannot be told: {far}");
            assert!(paths::store_root(&far).is_none() && !paths::adopted(&far) && paths::central_data_root(&far, &env).is_none(), "{far}");
            assert_eq!((paths::project_root(&far), paths::superproject_of(&far, &env)), (far.clone(), String::new()));
            assert_eq!(env.starts(), 0, "{far}");
        }
    }
    assert!(start.elapsed() < NOTHING_ASKED, "{:?}", start.elapsed());
}

/// A cloned repo can hold a `.git` file or a `commondir` that names any folder.
#[test]
fn a_git_folder_a_file_names_on_another_machine_is_not_read() {
    let scratch = Scratch::new();
    let env = Env::from_process();
    scratch.write("pointed/.git", &format!("gitdir: {FAR}/git\n"));
    let repo = scratch.folder("shared");
    init_repo(&repo);
    assert_eq!(repo_top(&repo, &env), Some(git(&repo, &["rev-parse", "--show-toplevel"])));
    scratch.folder("shared/below");
    scratch.write("shared/.git/commondir",&format!("{FAR}/git\n"));
    let start = Instant::now();
    for place in [scratch.at("pointed"), repo, scratch.at("shared/below")] {
        let file = format!("{place}/x.rs");
        assert_eq!((repo_top(&place, &env), paths::git_root(&place, &env)), (Some(String::new()), String::new()), "{place}");
        assert!(paths::git_root_of_file_checked(&file, &env).is_err(), "it cannot be told: {place}");
    }
    assert_eq!(env.starts(), 0, "git follows such a pointer itself");
    assert!(start.elapsed() < NOTHING_ASKED, "{:?}", start.elapsed());
}

/// Windows opens `repo.` as `repo`: a check asked about a file named that way must still find the project.
#[cfg(windows)]
#[test]
fn a_folder_spelled_with_a_dot_at_its_end_is_the_same_folder() {
    let scratch = Scratch::new();
    let env = Env::from_process();
    let repo = scratch.folder("repo");
    init_repo(&repo);
    scratch.write("repo/.ai/config.yml", "ids:\n");
    let top = git(&repo, &["rev-parse", "--show-toplevel"]);
    for file in ["repo/new/a.rs", "repo./a.rs", "repo./new/a.rs"] {
        assert_eq!(paths::git_root_of_file(&scratch.at(file), &env), top, "{file}");
        assert!(paths::store_root(&scratch.at(file)).is_some(), "{file}");
    }
}
