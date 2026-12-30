//! What somebody does in the data repo while the branch moves onto the remote's commits. A test starts at most 200
//! programs, one after another; each ends by itself.

use std::fs;

use hook_core::testing::TempDir;
use kit_base::Env;

use crate::git::Repo;
use crate::step_tests::{commit, complete, diverged, git, machine_env};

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

/// Has the remote gain files, and the data repo run `script` while it writes the incoming `early.md`.
fn while_files_are_written(made: &Diverged, incoming: &[(&str, &str)], script: &str) {
    let Diverged { env, data, remote, .. } = made;
    let other = format!("{}/other", data.trim_end_matches("/data"));
    commit(&other, env, &[&[("early.md", "e\n")], incoming].concat(), "more of theirs");
    git(&other, env, &["push", "-q", remote, "main"]);
    fs::create_dir_all(format!("{data}/.git/info")).expect("folder");
    fs::write(format!("{data}/.git/info/attributes"), "early.md filter=early\n").expect("attributes");
    fs::write(format!("{data}/.git/early.sh"), format!("cat\n{script}\n")).expect("a filter");
    git(data, env, &["config", "filter.early.smudge", "sh .git/early.sh"]);
}

#[test]
fn a_line_appended_to_a_log_while_the_files_are_written_stays_in_it() {
    let made = fixture("sync-late-line");
    while_files_are_written(&made, &[], "echo '{\"n\":\"late\"}' >> log.jsonl");
    let Diverged { env, data, remote, .. } = &made;
    assert!(Repo::new(data, env).sync_push().is_ok());
    let log = fs::read_to_string(format!("{data}/log.jsonl")).expect("the log");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 4, "{log}");
    assert_eq!(lines.last(), Some(&"{\"n\":\"late\"}"));
    assert_eq!(git(data, env, &["show", "HEAD:log.jsonl"]), git(remote, env, &["show", "main:log.jsonl"]));
    let own = fs::read_dir(format!("{}/.claude/claude-kit-state/claude-kit-sync", env.home_dir())).expect("the merge's index lay with this user's state");
    assert_eq!(own.count(), 0, "and is gone");
}

#[test]
fn a_commit_made_after_the_move_is_not_moved_away_with_it() {
    let made = fixture("sync-two-commits");
    // One session commits while the files are written, another right after the branch moved.
    let commit_on_top = "git update-ref refs/heads/main $(git commit-tree HEAD^{tree} -p HEAD -m";
    while_files_are_written(&made, &[], &format!("{commit_on_top} first)\n: > .git/armed"));
    let Diverged { env, data, .. } = &made;
    on_ref_change(data, &format!("[ -e .git/armed ] || exit 0\ncase \"$changes\" in *' HEAD'*|*refs/heads/main*) rm .git/armed; {commit_on_top} second);; esac"));
    let answer = Repo::new(data, env).sync_push();
    assert!(answer.as_ref().is_err_and(|failure| failure.kind == "left-out"), "{answer:?}");
    assert_eq!(git(data, env, &["log", "-1", "--format=%s"]), "second");
    let named = git(data, env, &["log", "--format=%s", "--glob=refs/kit-sync/*"]);
    assert!(named.lines().any(|subject| subject == "first"), "{named}");
}

#[test]
fn an_ignored_file_is_not_replaced_by_one_of_the_remote() {
    let made = fixture("sync-ignored");
    while_files_are_written(&made, &[("secret.md", "theirs\n"), ("notes/a.md", "theirs\n")], "");
    let Diverged { env, data, remote, old, .. } = &made;
    fs::write(format!("{data}/.git/info/exclude"), "secret.md\nnotes\n").expect("exclude");
    let repo = Repo::new(data, env);
    for mine in ["secret.md", "notes"] {
        fs::write(format!("{data}/{mine}"), "mine\n").expect("a file");
        let answer = repo.sync_push();
        assert!(answer.as_ref().is_err_and(|failure| failure.kind == "in-the-way" && failure.files == [mine]), "{answer:?}");
        assert_eq!(fs::read_to_string(format!("{data}/{mine}")).expect("mine"), "mine\n");
        assert_eq!(git(data, env, &["rev-parse", "HEAD"]), *old);
        fs::remove_file(format!("{data}/{mine}")).expect("moved away");
    }
    assert!(repo.sync_push().is_ok());
    assert_eq!(git(data, env, &["rev-parse", "HEAD"]), git(remote, env, &["rev-parse", "main"]));
}

#[test]
fn a_file_the_remote_renamed_by_its_letter_case_is_no_file_in_the_way() {
    let made = fixture("sync-case");
    let Diverged { env, data, remote, .. } = &made;
    let other = format!("{}/other", data.trim_end_matches("/data"));
    git(&other, env, &["mv", "kept.md", "Kept.md"]);
    git(&other, env, &["commit", "-q", "-m", "a new case"]);
    git(&other, env, &["push", "-q", remote, "main"]);
    let answer = Repo::new(data, env).sync_push();
    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(fs::read_to_string(format!("{data}/Kept.md")).expect("the file"), "k\n");
}

#[test]
fn work_begun_during_the_replay_stops_the_move() {
    let Diverged { env, data, remote, old, _temp } = &fixture("sync-begun");
    let repo = Repo::new(data, env);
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
