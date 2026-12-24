//! The cases of hooks/hand-write-detect.test.mjs, shell-attribution.test.mjs and the restore tests.

mod fixture;

use fixture::{blames, payload, Repo, SESSION};

const HAND: &str = "export const a = 9;\n";
const WRITER: &str = "node scratch.js";

#[test]
fn a_hand_write_is_refused_ledgered_and_told_how_to_fix() {
    let repo = Repo::new("hand");
    let answer = repo.run(SESSION, WRITER, || repo.write("src/a.mjs", HAND));
    assert!(blames(&answer, "src/a.mjs"), "{answer:?}");
    let text = answer.refusal.unwrap_or_default();
    assert!(text.starts_with("\nHAND WRITE: this shell call changed source by hand (check-id source-shell-write, KIT-T706):\n  src/a.mjs\n"), "{text}");
    assert!(text.contains("re-save it through Edit or Write") && !text.contains("Codex"), "{text}");
    assert_eq!(repo.flagged(SESSION), ["src/a.mjs"]);
    assert!(repo.flagged("S9").is_empty());
}

#[test]
fn an_untouched_dirty_file_is_not_the_calls_and_a_rewritten_one_is() {
    let repo = Repo::new("dirty");
    repo.write("src/b.mjs", "export const b = 5;\n");
    assert_eq!(repo.run(SESSION, WRITER, || {}).refusal, None);
    let again = repo.run(SESSION, WRITER, || repo.write("src/b.mjs", "export const b = 6;\n"));
    assert!(blames(&again, "src/b.mjs"), "{again:?}");
}

#[test]
fn more_files_than_are_shown_are_counted() {
    let repo = Repo::new("many");
    let answer = repo.run(SESSION, WRITER, || (0..12).for_each(|i| repo.write(&format!("src/n{i:02}.mjs"), HAND)));
    let text = answer.refusal.unwrap_or_default();
    assert!(text.contains("  src/n09.mjs\n  +2 more\n"), "{text}");
    assert_eq!(repo.flagged(SESSION).len(), 12);
}

#[test]
fn what_is_no_hand_write_passes() {
    let cases: &[(&str, &str, &str)] = &[
        ("cargo fmt", "src/a.mjs", HAND),
        ("git checkout -- src/a.mjs", "src/a.mjs", HAND),
        ("t status KIT-T1 done", "src/a.mjs", HAND),
        ("cat src/b.mjs | grep export", "src/a.mjs", HAND),
        ("cd rapid-game/rust && cargo check -p x 2>&1 | tail -30", "src/a.mjs", HAND),
        ("builds --run \"cargo test -p x\"", "src/a.mjs", HAND),
        (WRITER, "target/debug/out.rs", "x"),
        (WRITER, "out.json", "{}"),
        (WRITER, ".ai/notes.md", "x"),
    ];
    for (command, rel, text) in cases {
        let repo = Repo::new("spared");
        repo.write(".gitignore", "target/\n");
        repo.commit("ignore");
        let answer = repo.run(SESSION, command, || repo.write(rel, text));
        assert_eq!(answer.refusal, None, "{command} {rel}");
        assert!(repo.flagged(SESSION).is_empty(), "{command} {rel}");
    }
}

#[test]
fn a_call_that_can_write_owns_the_changed_file() {
    let cases = [
        ("Bash", "sed -i s/a/b/ src/a.mjs"),
        ("Bash", "cat src/b.mjs > src/a.mjs"),
        ("Bash", "builds --run \"node scratch.js\""),
        ("Bash", "( sed -i s/a/b/ src/a.mjs )"),
        ("Bash", "awk -f scratch.awk src/b.mjs"),
        ("PowerShell", "cargo check 2>&1 | Out-File src/a.mjs"),
    ];
    for (tool, command) in cases {
        let repo = Repo::new("blamed");
        let answer = repo.run_in(tool, SESSION, command, || repo.write("src/a.mjs", HAND));
        assert!(blames(&answer, "src/a.mjs"), "{command}: {answer:?}");
    }
}

#[test]
fn a_deleted_file_is_no_write() {
    let repo = Repo::new("gone");
    let answer = repo.run(SESSION, WRITER, || {
        let _ = std::fs::remove_file(repo.path("src/a.mjs"));
    });
    assert_eq!(answer.refusal, None);
}

#[test]
fn files_a_head_move_committed_are_the_landings() {
    let repo = Repo::new("landing");
    repo.write("src/b.mjs", "export const b = 5;\n");
    let answer = repo.run(SESSION, WRITER, || {
        repo.write("src/b.mjs", "export const b = 7;\n");
        repo.commit("landing");
        repo.write("src/a.mjs", HAND);
    });
    assert!(blames(&answer, "src/a.mjs"), "{answer:?}");
    assert_eq!(repo.flagged(SESSION), ["src/a.mjs"]);
}

#[test]
fn a_file_an_ignore_rule_of_the_call_hid_is_still_seen() {
    let repo = Repo::new("hidden");
    let answer = repo.run(SESSION, WRITER, || {
        repo.write(".gitignore", "src/c.mjs\n");
        repo.write("src/c.mjs", HAND);
    });
    assert!(blames(&answer, "src/c.mjs"), "{answer:?}");
}

#[test]
fn git_putting_content_back_is_no_write() {
    let repo = Repo::new("restore");
    repo.edit("S1|", "src/a.mjs", "export const a = 7;\n");
    let mixed = "git stash push -- src && ./run-tests.exe";
    assert_eq!(repo.run(SESSION, mixed, || repo.git(&["stash", "push", "-q", "--", "src"])).refusal, None);
    let pop = repo.run(SESSION, "git stash pop && ./run-tests.exe", || repo.git(&["stash", "pop", "-q"]));
    assert_eq!(pop.refusal, None, "{pop:?}");
    let hand = repo.run(SESSION, "git status && ./run-tests.exe", || repo.write("src/a.mjs", HAND));
    assert!(blames(&hand, "src/a.mjs"), "{hand:?}");
}

#[test]
fn content_a_commit_recorded_for_the_path_is_a_restore_only_when_git_runs() {
    let repo = Repo::new("history");
    repo.write("src/a.mjs", "export const a = 2;\n");
    repo.commit("second");
    let old = "export const a = 1;\n";
    let back = repo.run(SESSION, "git checkout HEAD~1 -- src/a.mjs && ./run-tests.exe", || repo.write("src/a.mjs", old));
    assert_eq!(back.refusal, None, "{back:?}");
    repo.git(&["checkout", "-q", "HEAD", "--", "src/a.mjs"]);
    let typed = repo.run(SESSION, "./run-tests.exe", || repo.write("src/a.mjs", old));
    assert!(blames(&typed, "src/a.mjs"), "{typed:?}");
}

#[test]
fn a_byte_identical_git_move_is_no_write() {
    let repo = Repo::new("rename");
    let answer = repo.run(SESSION, "git mv src/b.mjs src/c.mjs && ./run-tests.exe", || repo.git(&["mv", "src/b.mjs", "src/c.mjs"]));
    assert_eq!(answer.refusal, None, "{answer:?}");
}

#[test]
fn the_documented_exclusion_an_unadopted_repo_and_a_call_without_a_session_pass() {
    let excluded = Repo::new("excluded");
    excluded.write(".claude-kit-ignore.yaml", "source-shell-write:\n  - \"src/**\"\n");
    assert_eq!(excluded.run(SESSION, WRITER, || excluded.write("src/a.mjs", HAND)).refusal, None);

    let plain = Repo::bare("plain");
    assert_eq!(plain.run(SESSION, WRITER, || plain.write("src/a.mjs", HAND)).refusal, None);

    let repo = Repo::new("nosession");
    assert_eq!(repo.run("", WRITER, || repo.write("src/a.mjs", HAND)).refusal, None);
    let orphan = repo.call(payload("PostToolUse", "Bash", SESSION, "", "orphan", "x"), &[]);
    assert_eq!(orphan.refusal, None);
}

#[test]
fn a_snapshot_git_cannot_take_refuses_at_the_end() {
    let repo = Repo::new("broken");
    let id = repo.id();
    let damage = || std::fs::write(repo.path(".git/index"), "not an index").expect("fixture");
    damage();
    assert_eq!(repo.call(payload("PreToolUse", "Bash", SESSION, "", &id, WRITER), &[]).refusal, None);
    let answer = repo.call(payload("PostToolUse", "Bash", SESSION, "", &id, WRITER), &[]);
    let text = answer.refusal.unwrap_or_default();
    assert!(text.starts_with("\nHAND WRITE CHECK:") && text.contains("git status failed in "), "{text}");
}

#[test]
fn a_state_folder_that_cannot_be_used_refuses_at_the_start() {
    let repo = Repo::new("nostate");
    let file = repo.scratch("not-a-folder");
    std::fs::write(&file, "x").expect("fixture");
    let answer = repo.call(payload("PreToolUse", "Bash", SESSION, "", "t", WRITER), &[("CLAUDE_KIT_TURN_STATE", &file)]);
    let text = answer.refusal.unwrap_or_default();
    assert!(text.contains("its snapshot cannot be kept: the turn state folder ("), "{text}");
}
