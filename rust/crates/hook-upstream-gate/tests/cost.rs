//! What the hook costs: nothing on a command that is not its own, and a bounded number of git starts on a push.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Budget;
use hook_upstream_gate::CHECK;
use kit_base::Env;
use serde_json::json;

fn call(command: &str, cwd: &str) -> TestCall {
    let mut call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } })).cwd(cwd);
    let machine = Env::from_process();
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Some(value) = machine.get(name) {
            call = call.env(name, value);
        }
    }
    call
}

#[test]
fn a_command_that_submits_nothing_starts_no_program() {
    for command in ["ls -la", "git status", "cargo build -p hook-upstream-gate", "gh pr view 5", "git log --oneline"] {
        let verdict = call(command, "/nowhere").assert_within(CHECK, Budget::ORDINARY);
        assert!(!verdict.unwrap().is_refusal(), "{command}");
    }
}

#[test]
fn a_named_push_of_an_ordinary_repo_stays_inside_the_push_budget() {
    let dir = TempDir::new("upstream-cost");
    let repo = dir.path("repo");
    let env = Env::from_process();
    kit_base::exec::git(&["init", "-q", &repo], &dir.path(""), &env);
    kit_base::exec::git(&["remote", "add", "origin", "https://github.com/CSparks/mine.git"], &repo, &env);
    let push = || call("git push origin main", &repo);
    let budget = CHECK.budget_for(&push().build());
    let verdict = push().assert_within(CHECK, Budget { starts: 4, ..budget });
    assert!(!verdict.unwrap().is_refusal());
}
