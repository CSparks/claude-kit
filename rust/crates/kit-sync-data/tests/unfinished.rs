//! Git work a person has not finished in the data repo: the sync commits and pushes nothing, leaves the index as it is,
//! and goes on by itself afterwards. A test starts at most 700 programs, one after another; each ends by itself.

mod common;

use std::fs;
use std::process::Command;
use std::time::{Duration, Instant};

use common::{alert, fixture, git, link, NOW_MS};
use hook_core::testing::TestCall;
use hook_sync_data::{worker, CHECK, WORKER_ENV};
use kit_base::paths::central_data_root;
use serde_json::json;

const DISPUTED: &str = "projects/one/c.md";

struct Case {
    /// What the refusal names.
    said: &'static str,
    /// Steps that leave the work open. A conflict is an exit code other than 0.
    begin: &'static [&'static [&'static str]],
    finish: &'static [&'static str],
}

const CASES: [Case; 11] = [
    Case { said: "a rebase", begin: &[&["rebase", "side"]], finish: &["rebase", "--abort"] },
    Case { said: "a rebase", begin: &[&["rebase", "--apply", "side"]], finish: &["rebase", "--abort"] },
    Case { said: "a merge", begin: &[&["merge", "side"]], finish: &["merge", "--abort"] },
    Case { said: "a merge", begin: &[&["merge", "side"], &["add", DISPUTED]], finish: &["reset", "--merge"] },
    Case { said: "a cherry-pick", begin: &[&["cherry-pick", "side"]], finish: &["cherry-pick", "--abort"] },
    Case { said: "a cherry-pick", begin: &[&["cherry-pick", "side"], &["add", DISPUTED]], finish: &["reset", "--merge"] },
    Case { said: "a revert", begin: &[&["revert", "--no-commit", "ours"]], finish: &["reset", "--merge"] },
    Case { said: "a bisect", begin: &[&["bisect", "start"]], finish: &["bisect", "reset"] },
    Case { said: "no branch", begin: &[&["checkout", "-q", "--detach"]], finish: &["checkout", "-q", "main"] },
    Case { said: "unmerged", begin: &[&["merge", "--squash", "side"]], finish: &["reset", "--merge"] },
    Case { said: "a merge", begin: &[&["merge", "side"], &["add", DISPUTED]], finish: &["commit", "-q", "-m", "both"] },
];

/// Two branches that change one file differently: `main`, whose change is tagged `ours`, and `side`.
fn disputed(data: &str) {
    let write = |text: &str, message: &str| {
        fs::write(format!("{data}/{DISPUTED}"), text).expect("file");
        git(data, &["add", DISPUTED]);
        git(data, &["commit", "-q", "-m", message]);
    };
    write("base\n", "base");
    git(data, &["checkout", "-q", "-b", "side"]);
    write("side\n", "side");
    git(data, &["checkout", "-q", "main"]);
    write("main\n", "main");
    git(data, &["tag", "ours"]);
}

/// The index file, HEAD and the remote's branches.
fn state(tree: &str, remote: &str) -> (Vec<u8>, String, String) {
    let index = git(tree, &["rev-parse", "--path-format=absolute", "--git-path", "index"]);
    (fs::read(index).expect("an index"), git(tree, &["rev-parse", "HEAD"]), git(remote, &["for-each-ref"]))
}

/// Syncs while the work is open and after it was finished; what went wrong.
fn synced_around(Case { said, begin, finish }: &Case, label: &str, whole: bool) -> Option<String> {
    let (mut project, side, data, remote, env) = fixture(label);
    if whole {
        // A store that is no `projects/<name>` is synced as the whole repo.
        project = format!("{}/whole", side.dir);
        fs::create_dir_all(&project).expect("project");
        git(&project, &["init", "-q", "-b", "main"]);
        link(&format!("{data}/projects"), &format!("{project}/.ai"));
    }
    let session = format!("{data}/projects/one/SESSION.md");
    git(&data, &["add", "-A"]);
    git(&data, &["commit", "-q", "-m", "all"]);
    disputed(&data);
    for step in *begin {
        Command::new("git").args(["-C", &data]).args(*step).output().expect("git");
    }
    fs::write(&session, "during\n").expect("session");
    let before = state(&data, &remote);
    worker::run(&project, &env, NOW_MS);
    if state(&data, &remote) != before {
        return Some(format!("{begin:?} was staged, committed or pushed"));
    }
    if !alert(&side).contains(said) {
        return Some(format!("{begin:?} was refused with {:?}", alert(&side)));
    }
    git(&data, finish);
    fs::write(&session, "after\n").expect("session");
    worker::run(&project, &env, NOW_MS);
    let pushed = git(&remote, &["show", "main:projects/one/SESSION.md"]);
    (!alert(&side).is_empty() || pushed != "after").then(|| format!("{begin:?} once finished: {pushed:?} {:?}", alert(&side)))
}

fn every_case(label: &str, whole: bool) {
    let wrong: Vec<String> = CASES.iter().enumerate().filter_map(|(at, case)| synced_around(case, &format!("{label}{at}"), whole)).collect();
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), CASES.len(), wrong.join("\n"));
}

#[test]
fn work_a_person_left_open_is_not_synced_as_one_project() {
    every_case("open-one", false);
}

#[test]
fn work_a_person_left_open_is_not_synced_as_the_whole_repo() {
    every_case("open-all", true);
}

#[test]
fn a_commit_on_no_branch_is_not_pushed_when_nothing_else_changed() {
    let (project, side, data, remote, env) = fixture("open-push");
    git(&data, &["add", "-A"]);
    git(&data, &["checkout", "-q", "--detach"]);
    git(&data, &["commit", "-q", "-m", "of a person"]);
    let before = state(&data, &remote);
    worker::run(&project, &env, NOW_MS);
    assert!(state(&data, &remote) == before, "{}", git(&remote, &["for-each-ref"]));
    assert!(alert(&side).contains("no branch"), "{}", alert(&side));
    git(&data, &["checkout", "-q", "-B", "main"]);
    worker::run(&project, &env, NOW_MS);
    assert_eq!((alert(&side).as_str(), git(&remote, &["log", "-1", "--format=%s"]).as_str()), ("", "of a person"));
}

#[test]
fn a_session_that_points_git_at_another_repository_syncs_the_store_and_leaves_that_one_alone() {
    let (project, side, data, remote, env) = fixture("pointed");
    let other = format!("{}/other", side.dir);
    git(&side.dir, &["clone", "-q", &remote, &other]);
    fs::write(format!("{other}/mine.md"), "a person's\n").expect("file");
    git(&other, &["add", "mine.md"]);
    let before = state(&other, &remote);
    let mut pointed = env.clone();
    for (name, place) in [("GIT_DIR", "/.git"), ("GIT_WORK_TREE", ""), ("GIT_INDEX_FILE", "/.git/index"), ("GIT_OBJECT_DIRECTORY", "/.git/objects")] {
        pointed.set(name, &format!("{other}{place}"));
    }
    assert_eq!(central_data_root(&project, &pointed), central_data_root(&project, &env));
    // The Stop itself, which starts the worker with the session's environment.
    let mut call = TestCall::new(json!({ "hook_event_name": "Stop", "session_id": "pointed", "cwd": project })).cwd(&project);
    for (name, value) in pointed.iter() {
        call = call.env(name, value);
    }
    call.env(WORKER_ENV, env!("CARGO_BIN_EXE_kit-sync-data")).run(CHECK).expect("a verdict");
    let until = Instant::now() + Duration::from_secs(60);
    while !git(&remote, &["log", "-1", "--format=%s"]).starts_with("sync:") {
        assert!(Instant::now() < until, "nothing was pushed: {}", alert(&side));
        std::thread::sleep(Duration::from_millis(500));
    }
    // Waits for the end of that run and finds nothing left.
    worker::run(&project, &pointed, NOW_MS);
    assert_eq!(alert(&side), "");
    assert_eq!(git(&remote, &["show", "--name-only", "--format=", "main"]), "projects/one/SESSION.md");
    assert_eq!(git(&data, &["rev-parse", "HEAD"]), git(&remote, &["rev-parse", "main"]));
    let after = state(&other, &remote);
    assert!((after.0, after.1) == (before.0, before.1), "the other repository changed");
}

#[test]
fn work_left_open_in_a_linked_worktree_is_found_in_its_own_git_folder() {
    let (_project, side, data, remote, env) = fixture("open-linked");
    disputed(&data);
    let (tree, project) = (format!("{}/linked", side.dir), format!("{}/other", side.dir));
    git(&data, &["worktree", "add", "-q", "-b", "work", &tree, "main"]);
    fs::create_dir_all(&project).expect("project");
    git(&project, &["init", "-q", "-b", "main"]);
    link(&format!("{tree}/projects/one"), &format!("{project}/.ai"));
    git(&tree, &["revert", "--no-commit", "ours"]);
    fs::write(format!("{tree}/projects/one/SESSION.md"), "during\n").expect("session");
    let before = state(&tree, &remote);
    worker::run(&project, &env, NOW_MS);
    assert!(state(&tree, &remote) == before && alert(&side).contains("a revert"), "{}", alert(&side));
    git(&tree, &["reset", "--merge"]);
    worker::run(&project, &env, NOW_MS);
    assert_eq!((alert(&side).as_str(), git(&remote, &["show", "work:projects/one/SESSION.md"]).as_str()), ("", "during"));
}
