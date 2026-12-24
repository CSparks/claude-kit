//! The limits of the restore rules (hand-write-restore.test.mjs and hand-write-restore-history.test.mjs).

mod fixture;

use fixture::{blames, Repo, SESSION};

const HAND: &str = "export const a = 9;\n";
const EDITED: &str = "export const a = 7;\n";
const GIT: &str = "git status && ./run-tests.exe";
const EARLIER_MS: i64 = 60_000;

/// An Edit a minute old, older than the slack a parallel Edit gets.
fn earlier_edit(repo: &Repo, writer: &str) {
    repo.write("src/a.mjs", EDITED);
    repo.confirm(writer, "src/a.mjs", EDITED, EARLIER_MS);
}

fn stash_and_back(repo: &Repo) {
    repo.git(&["stash", "push", "-q", "--", "src"]);
    repo.git(&["stash", "pop", "-q"]);
    repo.write("src/a.mjs", HAND);
}

#[test]
fn edit_content_git_never_stored_is_no_restore() {
    let repo = Repo::new("unstored");
    earlier_edit(&repo, "S1|");
    repo.write("src/a.mjs", HAND);
    let answer = repo.run(SESSION, GIT, || repo.write("src/a.mjs", EDITED));
    assert!(blames(&answer, "src/a.mjs"), "{answer:?}");
}

#[test]
fn stored_edit_content_replays_only_with_git_in_the_command() {
    for (command, spared) in [(GIT, true), ("./run-tests.exe", false)] {
        let repo = Repo::new("replay");
        earlier_edit(&repo, "S1|");
        stash_and_back(&repo);
        let answer = repo.run(SESSION, command, || repo.write("src/a.mjs", EDITED));
        assert_eq!(answer.refusal.is_none(), spared, "{command}: {answer:?}");
    }
}

#[test]
fn a_stash_pop_of_content_no_edit_left_is_a_hand_write() {
    let repo = Repo::new("handpop");
    repo.write("src/a.mjs", HAND);
    repo.git(&["stash", "push", "-q", "--", "src"]);
    let answer = repo.run(SESSION, "git stash pop && ./run-tests.exe", || repo.git(&["stash", "pop", "-q"]));
    assert!(blames(&answer, "src/a.mjs"), "{answer:?}");
}

#[test]
fn another_writers_latest_edit_put_back_by_git_is_spared_in_any_call() {
    let repo = Repo::new("others");
    earlier_edit(&repo, "OTHER|agB");
    repo.git(&["stash", "push", "-q", "--", "src"]);
    let answer = repo.run(SESSION, "node scratch.js", || repo.git(&["stash", "pop", "-q"]));
    assert_eq!(answer.refusal, None, "{answer:?}");
}

#[test]
fn a_renamed_file_the_shell_then_changed_is_a_hand_write() {
    let repo = Repo::new("moved");
    let answer = repo.run(SESSION, "git mv src/a.mjs src/c.mjs && node scratch.js", || {
        repo.git(&["mv", "src/a.mjs", "src/c.mjs"]);
        repo.write("src/c.mjs", "export const a = 1;\nexport const z = 3;\n");
        repo.git(&["add", "src/c.mjs"]);
    });
    assert!(blames(&answer, "src/c.mjs"), "{answer:?}");
}

#[test]
fn the_restore_tree_verb_is_read_as_git() {
    for (command, spared) in [("restore-tree HEAD~1 src", true), ("./restore-tree HEAD~1 src", false), ("node restore-tree.mjs HEAD~1 src", false)] {
        let repo = Repo::new("tree");
        repo.write("src/a.mjs", "export const a = 2;\n");
        repo.commit("second");
        let answer = repo.run(SESSION, command, || repo.write("src/a.mjs", "export const a = 1;\n"));
        assert_eq!(answer.refusal.is_none(), spared, "{command}: {answer:?}");
    }
}
