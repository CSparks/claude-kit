//! An edit of a file in a submodule starts no program: the superproject is read from its index.

use hook_core::testing::{TempDir, TestCall};
use hook_pre_write::CHECK;
use serde_json::json;

fn git(dir: &str, args: &[&str]) -> String {
    let identity = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"];
    let done = std::process::Command::new("git").args(identity).args(args).current_dir(dir).output().expect("git");
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8_lossy(&done.stdout).trim().to_string()
}

#[test]
fn an_edit_in_a_submodule_starts_nothing() {
    let temp = TempDir::new("pre-write-submodule");
    let file = temp.write("outer/sub/src/lib.rs", "fn one() {}\n");
    let (outer, sub) = (temp.path("outer"), temp.path("outer/sub"));
    for repo in [&outer, &sub] {
        git(repo, &["init", "-q"]);
    }
    git(&sub, &["add", "-A"]);
    git(&sub, &["commit", "-qm", "one"]);
    let pin = format!("160000,{},sub", git(&sub, &["rev-parse", "HEAD"]));
    git(&outer, &["update-index", "--add", "--cacheinfo", &pin]);
    git(&outer, &["commit", "-qm", "one"]);

    let input = json!({ "file_path": file, "old_string": "one", "new_string": "two" });
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "session_id": "s", "agent_id": "a", "tool_input": input });
    let mut call = TestCall::new(payload).cwd(&outer);
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Ok(value) = std::env::var(name) {
            call = call.env(name, &value);
        }
    }
    let call = call
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
        .env("USERPROFILE", &temp.path("home"))
        .env("HOME", &temp.path("home"));
    let answer = call.assert_within(CHECK, CHECK.budget()).unwrap();
    assert!(answer.refusal.is_none(), "{:?}", answer.refusal);
}
