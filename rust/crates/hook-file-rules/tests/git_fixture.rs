//! The functions that ask git, on fixture repositories in a temp folder.

use std::process::Command;

use hook_core::testing::TempDir;
use hook_file_rules::data_repo::{data_project_pathspec, is_data_repo};
use hook_file_rules::gitlinks::{gitlink_paths, staged_pin, tree_pin, worktree_pin};
use hook_file_rules::push_hooks::wire_push_hook;
use hook_file_rules::push_pins::{pin_published, unpushed_pin_message, unpushed_pins_in, Pin};
use kit_base::Env;

fn git(dir: &str, args: &[&str]) -> String {
    let settings = ["user.name=t", "user.email=t@example.invalid", "commit.gpgsign=false", "core.hooksPath=no-hooks"];
    let mut run = Command::new("git");
    run.current_dir(dir);
    for setting in settings {
        run.args(["-c", setting]);
    }
    let done = run.args(args).output().expect("git runs");
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8_lossy(&done.stdout).trim().to_string()
}

#[test]
fn a_pointer_is_unpushed_until_the_submodule_remote_holds_it() {
    let temp = TempDir::new("file-rules-git");
    temp.write("super/sub/a.txt", "a");
    temp.write("super/top.txt", "t");
    temp.write("remote.git/.keep", "");
    let (top, sub, remote) = (temp.path("super"), temp.path("super/sub"), temp.path("remote.git"));
    git(&remote, &["init", "-q", "--bare"]);
    git(&sub, &["init", "-q"]);
    git(&sub, &["add", "a.txt"]);
    git(&sub, &["commit", "-qm", "a"]);
    let sha = git(&sub, &["rev-parse", "HEAD"]);
    git(&top, &["init", "-q"]);
    git(&top, &["add", "top.txt"]);
    git(&top, &["update-index", "--add", "--cacheinfo", &format!("160000,{sha},sub")]);
    git(&top, &["commit", "-qm", "pin"]);

    let env = Env::from_process();
    assert_eq!(gitlink_paths(&top, &env), ["sub"]);
    assert_eq!(staged_pin(&top, "sub", &env), sha);
    assert_eq!(tree_pin(&top, "HEAD", "sub", &env), sha);
    assert_eq!(worktree_pin(&top, "sub", &env), sha);
    assert_eq!(staged_pin(&top, "top.txt", &env), "");
    assert_eq!(tree_pin(&top, "HEAD", "absent", &env), "");

    let ask = |dir: &str, args: &[&str]| kit_base::exec::git(args, dir, &env);
    let unpushed = || unpushed_pins_in(&top, &gitlink_paths(&top, &env), &ask, &env);
    assert!(unpushed().is_empty(), "a submodule with no remote cannot be judged");
    git(&sub, &["remote", "add", "origin", &remote]);
    let pins = unpushed();
    assert_eq!(pins, [Pin { path: "sub".into(), sha: sha.clone() }]);
    let message = unpushed_pin_message(&top, &pins, "FOOTER");
    assert!(message.contains(&sha[..8]) && message.ends_with("FOOTER"), "{message}");
    git(&sub, &["push", "-q", "origin", "HEAD:refs/heads/main"]);
    assert!(pin_published(&top, "sub", &sha, &env));
    assert!(unpushed().is_empty());
}

/// Starts about 15 gits, one after the other.
#[test]
fn a_push_hook_is_wired_in_the_named_repo_wherever_the_session_points_git() {
    let temp = TempDir::new("file-rules-wire");
    temp.write("mine/.githooks/pre-push", "#!/bin/sh\n");
    temp.write("other/x", "x");
    temp.write("gitconfig", "");
    let (mine, other) = (temp.path("mine"), temp.path("other"));
    for repo in [&mine, &other] {
        git(repo, &["init", "-q"]);
        git(repo, &["add", "."]);
        std::fs::remove_dir_all(format!("{repo}/.git/hooks")).expect("the sample hooks");
    }
    let mut env = Env::from_process();
    for (name, value) in [("GIT_CONFIG_GLOBAL", temp.path("gitconfig")), ("GIT_CONFIG_NOSYSTEM", "1".to_string()), ("GIT_DIR", format!("{other}/.git"))] {
        env.set(name, &value);
    }
    let config = |repo: &str| std::fs::read_to_string(format!("{repo}/.git/config")).expect("a config");
    let before = config(&other);
    assert_eq!(wire_push_hook(&mine, &env), Ok(true));
    assert!(config(&mine).contains(".githooks") && config(&other) == before);
}

#[test]
fn the_data_repo_and_its_project_folder_are_asked_of_git() {
    let temp = TempDir::new("file-rules-data");
    temp.write("repo/projects/.ai/config.yml", "key: X\n");
    temp.write("repo/plain/.ai/config.yml", "key: Y\n");
    temp.write("outside/.ai/config.yml", "key: Z\n");
    temp.write("named/x", "x");
    let env = Env::from_process();
    for repo in ["repo", "named"] {
        git(&temp.path(repo), &["init", "-q"]);
    }
    assert!(!is_data_repo(&temp.path("named"), &env));
    git(&temp.path("named"), &["remote", "add", "origin", "https://example.invalid/Claude-Kit-Data.git"]);
    assert!(is_data_repo(&temp.path("named"), &env));
    assert_eq!(data_project_pathspec(&temp.path("repo/projects"), &env), Ok("projects/.ai".to_string()));
    assert_eq!(data_project_pathspec(&temp.path("repo/plain"), &env), Ok(String::new()));
    assert!(data_project_pathspec(&temp.path("outside"), &env).is_err());
}
