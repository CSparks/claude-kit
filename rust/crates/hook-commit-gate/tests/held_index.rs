//! A marked path is released by its staged blob and its working file, whatever the command says (KIT-T2366).

use hook_commit_gate::CHECK;
use kit_store::frameworks::hand_writes::{add_hand_writes, snapshot_slot};
use tree_changes::testing::Repo;

const FILE: &str = "src/a.mjs";
const OTHER: &str = "src/b.mjs";
const JUDGED: &str = "export const a = 7;\n";
const COMMIT: &str = "git commit -m \"change KIT-T1\"";

fn refusal(repo: &Repo, command: &str) -> String {
    CHECK.run(&repo.event("PreToolUse", "S1", "commit", command)).expect("the check runs").refusal.unwrap_or_default()
}

/// The hand-write hold's refusal, "" when this check lets the commit through.
fn held(repo: &Repo, command: &str) -> String {
    Some(refusal(repo, command)).filter(|text| text.contains("KIT-T706")).unwrap_or_default()
}

/// What an Edit or Write leaves in the ledgers: this session wrote the file.
fn edit(repo: &Repo, rel: &str, content: &str) {
    for (event, check) in [("PreToolUse", hook_pre_write::CHECK), ("PostToolUse", hook_tool_write_record::CHECK)] {
        let mut call = repo.event(event, "S1", "w1", "");
        let mut payload = call.payload.value().clone();
        payload["tool_name"] = "Write".into();
        payload["tool_input"] = serde_json::json!({ "file_path": repo.dir.path(&format!("repo/{rel}")), "content": content });
        call.payload = hook_core::Payload::from_value(payload).expect("a payload");
        assert_eq!(check.run(&call).expect("the check runs").refusal, None);
        repo.write(rel, content);
    }
}

/// A shell wrote the file and staged it; a tool then restored the working file.
fn shell_bytes_staged() -> Repo {
    let repo = Repo::new();
    repo.write(FILE, "export const a = 2;\n");
    repo.git(&["add", "--", FILE]);
    edit(&repo, FILE, JUDGED);
    // Flagged after the restoring write, which clears the flags that stood before it.
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", ""));
    add_hand_writes(&turns, &repo.root(), "S1", &[FILE.to_string()], 1, "call-A");
    repo
}

/// Beside the marked file, another writer's judged and staged one.
fn with_another_writers_file() -> Repo {
    let repo = shell_bytes_staged();
    edit(&repo, OTHER, "export const b = 1;\n");
    repo.git(&["add", "--", OTHER]);
    repo
}

#[test]
fn no_form_of_command_stands_for_the_staged_bytes() {
    let repo = shell_bytes_staged();
    for command in [
        COMMIT,
        "git add -A -- ':!src/a.mjs' && git commit -m \"change KIT-T1\"",
        "git add && git commit -m \"change KIT-T1\"",
        "git add src/a.mjs && git commit -m \"change KIT-T1\"",
        "git commit -m \"change KIT-T1\" -- src/a.mjs",
        "git commit -am \"change KIT-T1\"",
    ] {
        assert!(held(&repo, command).contains("stage it in one call"), "{command}");
    }
    repo.git(&["add", "--", FILE]);
    assert_eq!(held(&repo, COMMIT), "");
}

#[test]
fn a_glob_magic_nested_or_unknown_form_does_not_leave_a_marked_path_out() {
    let repo = with_another_writers_file();
    for command in [
        "git commit -m \"change KIT-T1\" -- \"src/*.mjs\"",
        "git commit -m \"change KIT-T1\" -- \":(glob)src/**\"",
        "git commit -m \"change KIT-T1\" -- src/b.mjs && git commit -m \"change KIT-T1\"",
        "bash -c \"git commit -m y\" && git commit -m \"change KIT-T1\" -- src/b.mjs",
        "git commit -m \"$(git commit -m y)\" -- src/b.mjs",
        "git commit --pathspec-from-file=list.txt -m \"change KIT-T1\"",
    ] {
        assert_ne!(held(&repo, command), "", "{command}");
    }
}

#[test]
fn a_plain_commit_of_other_files_passes_beside_a_marked_one() {
    let repo = with_another_writers_file();
    assert_eq!(held(&repo, "git commit -m \"change KIT-T1\" -- src/b.mjs"), "");
    assert_ne!(held(&repo, "git commit -m \"change KIT-T1\" -- src/b.mjs src/a.mjs"), "");
}

/// Beside a marked and changed file, a committed one that `git rm` took out.
fn with_a_removed_file() -> Repo {
    let repo = Repo::new();
    for file in [FILE, OTHER, "old/c.mjs"] {
        repo.write(file, "export const a = 2;\n");
    }
    repo.commit();
    repo.write(FILE, "export const a = 3;\n");
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", ""));
    add_hand_writes(&turns, &repo.root(), "S1", &[FILE.to_string()], 1, "call-A");
    repo.git(&["rm", "-q", "-r", "--", OTHER, "old"]);
    repo
}

#[test]
fn a_plain_commit_of_a_removed_file_passes_beside_a_marked_one() {
    let repo = with_a_removed_file();
    repo.dir.write("message.txt", "b is removed KIT-T1\n");
    let message = repo.dir.path("message.txt").replace('\\', "/");
    for command in [
        format!("git commit -q -F \"{message}\" -- {OTHER}"),
        format!("git commit -q -m \"b's program is removed KIT-T1\n\nCo-Authored-By: X <x@y.z>\" -- {OTHER}"),
        format!("cd '{}' && git commit -q -m \"KIT-T1\" -- {OTHER} old/c.mjs 2>&1 | tail -3", repo.root()),
    ] {
        assert_eq!(held(&repo, &command), "", "{command}");
    }
}

#[test]
fn a_removed_folder_or_an_unknown_path_leaves_no_marked_path_out() {
    let repo = with_a_removed_file();
    for named in ["old", "src/never.mjs", "src/b.mjs old"] {
        assert!(held(&repo, &format!("{COMMIT} -- {named}")).contains(FILE), "{named}");
    }
}

/// A commit typed after a folder change, with a folder option or with its output piped is judged by the files it names,
/// in the folder it runs in (KIT-D235).
#[test]
fn a_commit_named_from_another_folder_is_judged_by_its_files_there() {
    let repo = with_another_writers_file();
    let root = repo.root();
    for (before, option, after) in [
        (format!("cd '{root}' && "), String::new(), ""),
        (String::new(), format!("-C '{root}' "), ""),
        (format!("cd '{root}' && "), String::new(), " 2>&1 | grep -v 'LF will' | tail -5"),
        (String::new(), String::new(), " 2>&1 | tail -3"),
    ] {
        let commit = |files: &str| format!("{before}git {option}commit -m \"change KIT-T1\" -- {files}{after}");
        assert_eq!(held(&repo, &commit("src/b.mjs")), "", "{}", commit("src/b.mjs"));
        assert!(held(&repo, &commit("src/a.mjs")).contains(FILE), "{}", commit("src/a.mjs"));
    }
    // The files are read in the folder the commit runs in.
    for (named, is_held) in [("b.mjs", false), ("a.mjs", true)] {
        for command in [
            format!("cd '{root}/src' && git commit -m \"change KIT-T1\" -- {named}"),
            format!("git -C '{root}/src' commit -m \"change KIT-T1\" -- {named}"),
            format!("cd '{root}' && git -C src commit -m \"change KIT-T1\" -- {named}"),
        ] {
            assert_eq!(!held(&repo, &command).is_empty(), is_held, "{command}");
        }
    }
    assert_ne!(held(&repo, &format!("cd '{root}/src' && git commit -m \"change KIT-T1\" -- src/b.mjs")), "", "no such file there");
}

/// The message and the other checks are read as for the bare form.
#[test]
fn a_commit_named_from_another_folder_still_needs_its_ticket() {
    let repo = with_another_writers_file();
    let root = repo.root();
    for command in [
        "git commit -m \"change\" -- src/b.mjs".to_string(),
        format!("cd '{root}' && git commit -m \"change\" -- src/b.mjs"),
        format!("git -C '{root}' commit -m \"change\" -- src/b.mjs 2>&1 | tail -3"),
    ] {
        assert!(refusal(&repo, &command).contains("plan-of-record"), "{command}: {}", refusal(&repo, &command));
    }
}

#[test]
fn a_root_a_folder_or_an_abbreviated_option_leaves_no_marked_path_out() {
    let repo = with_another_writers_file();
    for command in [
        format!("{COMMIT} -- '{}'", repo.root()),
        format!("{COMMIT} -- {}", repo.root()),
        format!("{COMMIT} -- src"),
        format!("{COMMIT} --inc -- src/b.mjs"),
        format!("{COMMIT} --al -- src/b.mjs"),
    ] {
        assert_ne!(held(&repo, &command), "", "{command}");
    }
}

#[test]
fn a_powershell_command_leaves_no_marked_path_out() {
    let repo = with_another_writers_file();
    let mut call = repo.event("PreToolUse", "S1", "commit", "git commit -m (git commit -m \"KIT-T1\") -- src/b.mjs");
    let mut payload = call.payload.value().clone();
    payload["tool_name"] = "PowerShell".into();
    call.payload = hook_core::Payload::from_value(payload).expect("a payload");
    let refused = CHECK.run(&call).expect("the check runs").refusal.unwrap_or_default();
    assert!(refused.contains("KIT-T706"), "{refused}");
}

#[test]
fn an_unposted_snapshot_finds_a_file_git_treats_as_unchanged() {
    for flag in ["--assume-unchanged", "--skip-worktree"] {
        let repo = Repo::new();
        repo.write(FILE, JUDGED);
        repo.commit();
        repo.git(&["update-index", flag, FILE]);
        let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", ""));
        turns.write(&repo.root(), &serde_json::json!({ "canWrite": true, "ts": 1, "failed": true }), &snapshot_slot("S1", "c1"));
        repo.write(FILE, "export const a = 2;\n");
        assert!(held(&repo, COMMIT).contains(FILE), "{flag}");
    }
}

#[test]
fn an_entry_git_treats_as_unchanged_is_held_by_its_staged_blob() {
    for flag in ["--assume-unchanged", "--skip-worktree"] {
        let repo = shell_bytes_staged();
        repo.git(&["commit", "-q", "-m", "x"]);
        repo.git(&["update-index", flag, FILE]);
        assert_ne!(held(&repo, "git commit -m \"change KIT-T1\" -- src/a.mjs"), "", "{flag}");
    }
}

#[test]
fn an_index_that_cannot_be_read_refuses_with_the_reason() {
    let repo = shell_bytes_staged();
    repo.write(".git/index", "damaged");
    let refused = refusal(&repo, COMMIT);
    assert!(refused.contains("git could not say") && refused.contains("index"), "{refused}");
}

/// The refusal names what is wrong and how it is cleared: the staged copy, not the way the file came to be marked.
#[test]
fn a_staged_copy_of_its_own_is_named_in_the_refusal() {
    let refused = held(&shell_bytes_staged(), COMMIT);
    assert!(refused.contains("the index holds bytes that neither the working file nor the last commit has"), "{refused}");
}

/// A marked file that is the last commit's, in the index and on disk, gives a commit nothing to carry.
fn marked_and_committed() -> Repo {
    let repo = Repo::new();
    repo.write(FILE, "export const a = 2;\n");
    repo.commit();
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", ""));
    add_hand_writes(&turns, &repo.root(), "S1", &[FILE.to_string()], 1, "call-A");
    repo
}

#[test]
fn a_marked_file_identical_to_the_last_commit_is_released() {
    let repo = marked_and_committed();
    repo.write(OTHER, "export const b = 1;\n");
    edit(&repo, OTHER, "export const b = 1;\n");
    repo.git(&["add", "--", OTHER]);
    assert_eq!(held(&repo, COMMIT), "");
}

#[test]
fn a_marked_file_with_an_uncommitted_change_stays_held() {
    let changes: [(&str, fn(&Repo)); 3] = [
        ("on disk", |repo| repo.write(FILE, "export const a = 3;\n")),
        ("staged, disk as committed", |repo| {
            repo.write(FILE, "export const a = 3;\n");
            repo.git(&["add", "--", FILE]);
            repo.write(FILE, "export const a = 2;\n");
        }),
        ("removed", |repo| repo.remove(FILE)),
    ];
    for (what, change) in changes {
        let repo = marked_and_committed();
        change(&repo);
        assert!(held(&repo, COMMIT).contains(FILE), "{what}");
    }
}

#[test]
fn a_commit_with_no_marks_passes_as_before() {
    let repo = Repo::new();
    repo.write(FILE, "export const a = 2;\n");
    repo.git(&["add", "--", FILE]);
    edit(&repo, FILE, JUDGED);
    for command in [COMMIT, "git add src/a.mjs && git commit -m \"change KIT-T1\""] {
        assert_eq!(held(&repo, command), "", "{command}");
    }
}
