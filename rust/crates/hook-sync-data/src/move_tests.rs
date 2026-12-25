//! What somebody does in the data repo while the branch moves onto the remote's commits. A test starts at most 200
//! programs, one after another; each ends by itself.

use std::fs;

use hook_core::testing::TempDir;
use kit_base::Env;

use crate::git::Repo;
use crate::step_tests::{complete, diverged, git, machine_env};

struct Diverged {
    _temp: TempDir,
    env: Env,
    data: String,
    remote: String,
    old: String,
}

fn fixture(label: &str) -> Diverged {
    let temp = TempDir::new(label);
    let env = machine_env(&temp.path(""));
    let dir = temp.path("seed");
    diverged(&dir, &env);
    let data = format!("{dir}/data");
    let old = git(&data, &env, &["rev-parse", "HEAD"]);
    Diverged { _temp: temp, env, data, remote: format!("{dir}/remote.git"), old }
}

/// Has the data repo run `script` on every change of a ref; git gives it the changes to read and the stage as `$1`.
fn on_ref_change(data: &str, script: &str) {
    let hook = format!("{data}/.git/hooks/reference-transaction");
    fs::create_dir_all(format!("{data}/.git/hooks")).expect("folder");
    fs::write(&hook, format!("#!/bin/sh\n[ \"$1\" = committed ] || exit 0\nchanges=$(cat)\n{script}\n")).expect("a hook");
    #[cfg(unix)]
    fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("mode");
}

#[test]
fn work_begun_during_the_replay_stops_the_move() {
    let Diverged { env, data, remote, old, _temp } = &fixture("sync-begun");
    let repo = Repo { root: data, env };
    let theirs = git(remote, env, &["rev-parse", "main"]);
    for (begin, end) in [
        ("cp .git/refs/heads/main .git/MERGE_HEAD", &["merge", "--quit"][..]),
        ("cp .git/refs/heads/main .git/HEAD", &["symbolic-ref", "HEAD", "refs/heads/main"][..]),
    ] {
        on_ref_change(data, &format!("case \"$changes\" in *refs/kit-sync/before/*) {begin};; esac"));
        let answer = repo.sync_push();
        assert!(answer.as_ref().is_err_and(|failure| failure.kind == "unfinished"), "{begin}: {answer:?}");
        fs::remove_file(format!("{data}/.git/hooks/reference-transaction")).expect("the hook");
        git(data, env, &["update-ref", "-d", &format!("refs/kit-sync/before/{old}")]);
        git(data, env, end);
        assert_eq!([git(data, env, &["rev-parse", "HEAD"]), git(remote, env, &["rev-parse", "main"])], [old.clone(), theirs.clone()]);
    }
    assert!(repo.sync_push().is_ok_and(|rebased| rebased) && complete(remote, env, "main"));
}
