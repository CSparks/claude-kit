//! The ledgers the write hooks leave, read by the gate at the commit. Commands are text only: the test's own code
//! changes the files.

use hook_commit_gate::CHECK;
use hook_core::testing::TestCall;
use hook_core::{Answer, Budget, Call, Check};
use kit_store::checkout_holder::{holders_dir, Claim, Holders};
use serde_json::{json, Value};
use tree_changes::testing::Repo;

fn run(check: &dyn Check, call: &Call) -> Answer {
    check.run(call).expect("the check runs")
}

fn tool(repo: &Repo, event: &str, rel: &str, content: &str) -> Call {
    let file = repo.dir.path(&format!("repo/{rel}"));
    let payload: Value = json!({
        "hook_event_name": event, "session_id": "S1", "tool_use_id": "w1", "tool_name": "Write",
        "tool_input": { "file_path": file, "content": content }, "tool_response": {},
    });
    let mut call = TestCall::new(payload).cwd(&repo.dir.path("repo")).now_ms(kit_base::Clock::system().now_ms).build();
    call.env = repo.env.for_event();
    call
}

/// What an Edit or Write leaves: judged before, recorded after.
fn edit(repo: &Repo, rel: &str, content: &str) {
    assert_eq!(run(hook_pre_write::CHECK, &tool(repo, "PreToolUse", rel, content)).refusal, None);
    repo.write(rel, content);
    run(hook_tool_write_record::CHECK, &tool(repo, "PostToolUse", rel, content));
}

fn shell(repo: &Repo, id: &str, command: &str, action: impl FnOnce()) {
    let watching = [hook_hand_write_detect::CHECK, hook_shell_writes::CHECK];
    for check in watching {
        run(check, &repo.event("PreToolUse", "S1", id, command));
    }
    action();
    for check in watching {
        run(check, &repo.event("PostToolUse", "S1", id, command));
    }
}

fn commit(repo: &Repo) -> String {
    let command = "git add -- src && git commit -m \"change KIT-T1\"";
    run(CHECK, &repo.event("PreToolUse", "S1", "commit", command)).refusal.unwrap_or_default()
}

#[test]
fn a_file_the_tool_edited_commits_and_one_the_shell_wrote_does_not_until_the_tool_saves_it() {
    let repo = Repo::new();
    edit(&repo, "src/a.mjs", "export const a = 3;\n");
    assert_eq!(commit(&repo), "");

    shell(&repo, "c1", "node scratch.js", || repo.write("src/b.mjs", "export const b = 4;\n"));
    let refused = commit(&repo);
    assert!(refused.contains("written by a shell call") && refused.contains("  src/b.mjs"), "{refused}");
    assert!(!refused.contains("src/a.mjs"), "{refused}");

    edit(&repo, "src/b.mjs", "export const b = 5;\n");
    assert_eq!(commit(&repo), "");
}

#[test]
fn a_file_no_hook_saw_this_session_write_is_refused_beside_one_the_shell_was_credited_with() {
    let repo = Repo::new();
    // The listings of running calls are the process's own, so each test's call has an id of its own.
    shell(&repo, "c2", "node gen.js", || repo.write("src/made.json", "{}\n"));
    assert_eq!(commit(&repo), "");

    repo.write("src/theirs.json", "{}\n");
    let refused = commit(&repo);
    assert!(refused.contains("were not written by this session") && refused.contains("  src/theirs.json"), "{refused}");
    assert!(!refused.contains("src/made.json"), "{refused}");
}

#[test]
fn a_write_the_pre_write_never_judged_is_judged_at_the_commit() {
    let repo = Repo::new();
    let long = "export const a = 3;\n".repeat(700);
    hook_pre_write::CHECK.at_limit(&tool(&repo, "PreToolUse", "src/a.mjs", &long));
    repo.write("src/a.mjs", &long);
    let refused = commit(&repo);
    assert!(refused.contains("judged now and not passed") && refused.contains("  src/a.mjs"), "{refused}");

    edit(&repo, "src/a.mjs", "export const a = 4;\n");
    assert_eq!(commit(&repo), "");
}

#[test]
fn a_file_another_writer_holds_stays_out_of_the_commit() {
    let repo = Repo::new();
    repo.write("src/a.mjs", "export const a = 3;\n");
    let holders = Holders { dir: holders_dir(&repo.env) };
    let (root, now_ms) = (repo.root(), kit_base::Clock::system().now_ms);
    let head = kit_base::repo_fs::head_commit(&root);
    holders.claim_file(&Claim { tree: &root, session: "S2", agent: "", label: "", rel: "src/a.mjs", head: &head, now_ms });
    let refused = commit(&repo);
    assert!(refused.contains("uncommitted work of another live writer") && refused.contains("session S2"), "{refused}");
}

#[test]
fn a_command_that_cannot_commit_starts_nothing() {
    let repo = Repo::new();
    let passed_the_text = ["git add -A", "git add -- src", "git log --grep=commit", "git stash list # add"];
    for command in ["ls -la", "git status", "git log --oneline -5", "cargo check -p x", "npm run build", "rg commit src"].into_iter().chain(passed_the_text) {
        let call = TestCall::new(json!({
            "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command },
        }))
        .cwd(&repo.dir.path("repo"));
        assert_eq!(call.assert_within(CHECK, Budget::ORDINARY).expect("runs"), Answer::pass(), "{command}");
    }
}
