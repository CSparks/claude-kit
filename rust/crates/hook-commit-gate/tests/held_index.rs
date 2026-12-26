//! A marked path is released by the bytes the commit takes, whatever the command says it will stage (KIT-T2366).

use hook_commit_gate::CHECK;
use kit_store::frameworks::hand_writes::add_hand_writes;
use tree_changes::testing::Repo;

const FILE: &str = "src/a.mjs";
const JUDGED: &str = "export const a = 7;\n";

/// The hand-write hold's refusal, "" when this check lets the commit through.
fn held(repo: &Repo, command: &str) -> String {
    let refused = CHECK.run(&repo.event("PreToolUse", "S1", "commit", command)).expect("the check runs").refusal;
    refused.filter(|text| text.contains("KIT-T706")).unwrap_or_default()
}

/// What an Edit or Write leaves in the ledgers: this session wrote the file.
fn edit(repo: &Repo, content: &str) {
    for (event, check) in [("PreToolUse", hook_pre_write::CHECK), ("PostToolUse", hook_tool_write_record::CHECK)] {
        let mut call = repo.event(event, "S1", "w1", "");
        let mut payload = call.payload.value().clone();
        payload["tool_name"] = "Write".into();
        payload["tool_input"] = serde_json::json!({ "file_path": repo.dir.path(&format!("repo/{FILE}")), "content": content });
        call.payload = hook_core::Payload::from_value(payload).expect("a payload");
        assert_eq!(check.run(&call).expect("the check runs").refusal, None);
        repo.write(FILE, content);
    }
}

/// A shell wrote the file and staged it; a tool then restored the working file.
fn shell_bytes_staged() -> Repo {
    let repo = Repo::new();
    repo.write(FILE, "export const a = 2;\n");
    repo.git(&["add", "--", FILE]);
    edit(&repo, JUDGED);
    // Flagged after the restoring write, which clears the flags that stood before it.
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", ""));
    add_hand_writes(&turns, &repo.root(), "S1", &[FILE.to_string()], 1, "call-A");
    repo
}

#[test]
fn no_add_in_the_command_stands_for_the_staged_bytes() {
    let repo = shell_bytes_staged();
    for command in [
        "git commit -m \"change KIT-T1\"",
        "git add -A -- ':!src/a.mjs' && git commit -m \"change KIT-T1\"",
        "git add -A -- ':^src/a.mjs' && git commit -m \"change KIT-T1\"",
        "git add && git commit -m \"change KIT-T1\"",
        "git add src/a.mjs && git commit -m \"change KIT-T1\"",
    ] {
        assert!(held(&repo, command).contains("stage the file in one call"), "{command}");
    }
    repo.git(&["add", "--", FILE]);
    assert_eq!(held(&repo, "git commit -m \"change KIT-T1\""), "");
}

#[test]
fn a_hidden_earlier_commit_has_the_index_judged_too() {
    let repo = shell_bytes_staged();
    assert_eq!(held(&repo, "git commit -m \"change KIT-T1\" -- src/a.mjs"), "");
    for command in [
        "bash -c \"git commit -m y\" && git commit -m \"change KIT-T1\" -- src/a.mjs",
        "(git commit -m y) && git commit -m \"change KIT-T1\" -- src/a.mjs",
        "echo $(git commit -m y) && git commit -m \"change KIT-T1\" -- src/a.mjs",
    ] {
        assert_ne!(held(&repo, command), "", "{command}");
    }
}

#[test]
fn an_entry_git_treats_as_unchanged_is_held_though_named() {
    for flag in ["--assume-unchanged", "--skip-worktree"] {
        let repo = shell_bytes_staged();
        repo.git(&["add", "--", FILE]);
        repo.commit();
        repo.git(&["update-index", flag, FILE]);
        repo.write(FILE, "export const a = 3;\n");
        assert_ne!(held(&repo, "git commit -m \"change KIT-T1\" -- src/a.mjs"), "", "{flag}");
    }
}

#[test]
fn a_path_with_no_mark_commits_as_before() {
    let repo = Repo::new();
    repo.write(FILE, "export const a = 2;\n");
    repo.git(&["add", "--", FILE]);
    edit(&repo, JUDGED);
    for command in ["git commit -m \"change KIT-T1\"", "git add src/a.mjs && git commit -m \"change KIT-T1\""] {
        assert_eq!(held(&repo, command), "", "{command}");
    }
}
