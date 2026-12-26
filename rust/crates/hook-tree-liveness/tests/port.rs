#[path = "../../hook-edit-rules/tests/compare/mod.rs"]
mod compare;

use compare::both;
use hook_core::testing::{TempDir, TestCall};
use hook_core::{Budget, Check};
use hook_parity::Side;
use hook_tree_liveness::CHECK;
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("other/.ai/config.yml", "");
    side.write("other/changed.js", "x();\n");
    let done = std::process::Command::new("git").args(["init", "-q"]).arg(format!("{}/other", side.dir)).status().unwrap();
    assert!(done.success());
}

#[test]
fn a_live_foreign_repo_is_warned_of_as_the_hook_does() {
    let foreign = |side: &Side| json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_input": { "file_path": format!("{}/other/a.js", side.dir) } });
    let own = |side: &Side| json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_input": { "file_path": format!("{}/a.js", side.repo) } });
    let once = both(CHECK, seed, &[&foreign]);
    assert_eq!(once.differs, None);
    assert!(once.javascript.stderr.contains("looks LIVE"), "{}", once.javascript.stderr);
    // The second edit of the turn says nothing.
    let twice: [&dyn Fn(&Side) -> Value; 2] = [&foreign, &foreign];
    assert_eq!(both(CHECK, seed, &twice).differs, None);
    assert_eq!(both(CHECK, seed, &[&own]).differs, None);
}

#[test]
fn a_quiet_foreign_repo_is_asked_of_git_once_a_minute_and_later_edits_start_nothing() {
    const LATER_MS: i64 = 1_000;
    const PAST_RECHECK_MS: i64 = 61_000;
    let temp = TempDir::new("tree-liveness-quiet");
    for repo in ["repo", "other"] {
        std::fs::create_dir_all(temp.path(&format!("{repo}/.ai"))).unwrap();
        let done = std::process::Command::new("git").args(["init", "-q"]).arg(temp.path(repo)).status().unwrap();
        assert!(done.success());
    }
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_input": { "file_path": temp.path("other/a.js") } });
    let start = TestCall::new(payload.clone()).build().clock.now_ms;
    let edit = |after_ms: i64| {
        let system = |name: &str| std::env::var(name).unwrap_or_default();
        TestCall::new(payload.clone())
            .cwd(&temp.path("repo"))
            .env("PATH", &system("PATH"))
            .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
            .now_ms(start + after_ms)
    };
    let looks = |after_ms: i64| {
        let call = edit(after_ms).build();
        assert_eq!(CHECK.run(&call).unwrap().notes, "");
        (call.env.starts(), CHECK.budget_for(&call))
    };

    let (starts, budget) = looks(0);
    assert!(starts > 0 && starts <= budget.starts, "the first look started {starts}, its budget is {}", budget.starts);

    edit(LATER_MS).assert_within(CHECK, Budget::ORDINARY).unwrap();
    assert_eq!(looks(LATER_MS), (0, Budget::ORDINARY));
    assert!(looks(PAST_RECHECK_MS).0 > 0, "a later look asks git again");
}

#[test]
fn an_edit_in_the_sessions_own_repo_starts_nothing() {
    let temp = TempDir::new("tree-liveness");
    temp.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    temp.write("repo/.git/config", "[core]\n\trepositoryformatversion = 0\n");
    std::fs::create_dir_all(temp.path("repo/.git/objects")).unwrap();
    std::fs::create_dir_all(temp.path("repo/.git/refs")).unwrap();
    let file = temp.write("repo/a.js", "x();\n");
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_input": { "file_path": file } });
    let answer = TestCall::new(payload).cwd(&temp.path("repo")).assert_within(&hook_tree_liveness::TreeLiveness, CHECK.budget()).unwrap();
    assert_eq!(answer.notes, "");
}
