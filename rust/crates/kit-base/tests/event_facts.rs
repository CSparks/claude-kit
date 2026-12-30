//! Program starts are counted where they are charged, and what one event learned is learned once.

mod common;

use std::cell::Cell;
use std::time::{Duration, SystemTime};

use common::{git, init_repo, Scratch};
use kit_base::file_memo::{shared_text, FileMemo};
use kit_base::repo_fs::branch;
use kit_base::tree_state::{tree_state, Changed};
use kit_base::{exec, paths, Env};

fn repo_with_a_commit(scratch: &Scratch) -> String {
    let repo = scratch.folder("repo");
    init_repo(&repo);
    scratch.write("repo/old.txt", "one\ntwo\nthree\n");
    scratch.write("repo/kept.txt", "x");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    repo
}

#[test]
fn a_start_counts_for_its_check_from_any_thread_and_for_no_other() {
    let event = Env::from_process().for_event();
    let (one, other) = (event.counted_apart(), event.counted_apart());
    let theirs = one.clone();
    std::thread::spawn(move || exec::run_status("git", &["--version"], ".", &theirs)).join().expect("the helper ends");
    exec::git(&["--version"], ".", &one);
    exec::run_status("no-such-program-kit", &[], ".", &one);
    assert_eq!((one.starts(), other.starts(), event.starts(), event.shared_starts()), (3, 0, 0, 0));
    let named = event.programs();
    assert!(named.len() == 2 && named.iter().all(|line| line.ends_with(" ms: git --version")), "each program that ran, with its time: {named:?}");
    assert!(event.for_event().programs().is_empty(), "another event has its own");
}

#[test]
fn the_common_git_facts_start_no_program() {
    let scratch = Scratch::new();
    let repo = repo_with_a_commit(&scratch);
    scratch.write("repo/.ai/config.yml", "ids:\n");
    let env = Env::from_process();
    let file = scratch.at("repo/new/x.rs");
    assert_eq!(paths::git_root_of_file_checked(&file, &env), Ok(git(&repo, &["rev-parse", "--show-toplevel"])));
    let root = paths::git_root(&repo, &env);
    assert!(paths::adopted(&root) && paths::central_data_root(&repo, &env).is_none());
    for name in ["main", "topic/one"] {
        if name != "main" {
            git(&repo, &["checkout", "-q", "-b", name]);
        }
        assert_eq!((branch(&root).as_str(), git(&repo, &["branch", "--show-current"]).as_str()), (name, name));
    }
    git(&repo, &["checkout", "-q", "--detach"]);
    assert_eq!(branch(&root), "");
    assert_eq!(env.starts(), 0);

    let bare = scratch.folder("bare");
    git(&bare, &["init", "-q", "--bare"]);
    assert_eq!(paths::git_root_of_file_checked(&scratch.at("x.rs"), &env), Ok(String::new()));
    assert!(paths::git_root_of_file_checked(&format!("{bare}/x.rs"), &env).is_err(), "a bare repo is not no repo");
    assert_eq!(env.starts(), 0, "the folders tell both");
}

#[test]
fn the_tree_is_asked_once_per_event_and_a_failure_is_no_clean_tree() {
    let scratch = Scratch::new();
    let repo = repo_with_a_commit(&scratch);
    git(&repo, &["mv", "old.txt", "new name.txt"]);
    scratch.write("repo/kept.txt", "changed");
    scratch.write("repo/deep/er/extra.txt", "x");
    let event = Env::from_process().for_event();
    let (one, other) = (event.counted_apart(), event.counted_apart());
    let state = tree_state(&repo, &one).expect("git answers");
    let entry = |index, worktree, path: &str, from: Option<&str>| Changed { index, worktree, path: path.into(), from: from.map(str::to_string) };
    assert_eq!(
        *state,
        [entry(' ', 'M', "kept.txt", None), entry('R', ' ', "new name.txt", Some("old.txt")), entry('?', '?', "deep/er/extra.txt", None)]
    );
    assert_eq!(tree_state(&repo, &other), Ok(state));
    assert_eq!((event.shared_starts(), one.starts(), other.starts()), (1, 0, 0));

    scratch.write("repo/later.txt", "x");
    assert_eq!(tree_state(&repo, &event.for_event()).expect("git answers").len(), 4, "the next event asks again");
    assert!(tree_state(&scratch.folder("plain"), &event).is_err() && tree_state("", &event).is_err());
}

#[test]
fn events_that_came_together_share_one_status_and_a_later_one_asks_again() {
    let scratch = Scratch::new();
    let repo = repo_with_a_commit(&scratch);
    let session = |name: &str| {
        let mut env = Env::from_process();
        env.set("CLAUDE_CODE_SESSION_ID", name);
        env.for_event()
    };
    let together: Vec<Env> = ["a", "b", "c", "d"].map(session).into();
    let states: Vec<_> = std::thread::scope(|scope| {
        let asking: Vec<_> = together.iter().map(|event| scope.spawn(|| tree_state(&repo, event))).collect();
        asking.into_iter().map(|one| one.join().expect("an answer").expect("git answers").len()).collect()
    });
    let starts = |events: &[Env]| events.iter().map(Env::shared_starts).sum::<u32>();
    assert_eq!((states, starts(&together)), (vec![0; 4], 1));

    let early = session("early");
    let mut steered = session("steered");
    steered.set("GIT_CONFIG_NOSYSTEM", "1");
    scratch.write("repo/written.txt", "x");
    let late = session("late");
    let seen = |event: &Env| tree_state(&repo, event).expect("git answers").len();
    assert_eq!((seen(&early), seen(&steered)), (1, 1));
    assert_eq!(starts(&[early, steered]), 2, "other git settings, another status");
    scratch.write("repo/more.txt", "x");
    let last = session("last");
    assert_eq!((seen(&late), seen(&last)), (1, 2), "the first came before the second file and may miss it; the last may not");
}

#[test]
fn a_file_is_read_again_only_after_it_changed() {
    let scratch = Scratch::new();
    let file = scratch.write("a.txt", "one");
    let made = Cell::new(0);
    let memo: FileMemo<u32> = FileMemo::new();
    let get = || {
        *memo.get(&file, || {
            made.set(made.get() + 1);
            made.get()
        })
    };
    assert_eq!((get(), get()), (1, 2), "a file written just now may change within its time stamp");
    let age = |seconds: u64| {
        let open = std::fs::OpenOptions::new().write(true).open(&file).expect("open");
        open.set_modified(SystemTime::now() - Duration::from_secs(seconds)).expect("set the time");
    };
    age(60);
    assert_eq!((get(), get()), (3, 3));
    age(30);
    assert_eq!((get(), get()), (4, 4));
    std::fs::remove_file(&file).expect("remove");
    assert_eq!((get(), get()), (5, 6));

    let event = Env::default().for_event();
    assert_eq!(shared_text(&file, &event), None);
    scratch.write("a.txt", "two");
    assert_eq!(shared_text(&file, &event), None, "one event sees one state");
    assert_eq!(shared_text(&file, &event.for_event()).as_deref(), Some("two"));
}
