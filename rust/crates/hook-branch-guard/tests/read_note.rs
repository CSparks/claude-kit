//! A git command that only reads runs with one line when its quoting cannot be judged (KIT-D239).

use hook_branch_guard::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_core::Answer;
use serde_json::json;

fn ask(temp: &TempDir, command: &str) -> Answer {
    // This crate's folder: inside an adopted repository.
    let repo = env!("CARGO_MANIFEST_DIR");
    let call = TestCall::new(json!({
        "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "S1", "cwd": repo,
        "tool_input": { "command": command },
    }))
    .cwd(repo)
    .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"));
    call.run(CHECK).expect("never a fault")
}

#[test]
fn a_read_runs_and_a_command_that_may_move_stays_refused() {
    let temp = TempDir::new("branch-guard-read-note");
    let read = ask(&temp, "git log --oneline --grep=\"branch \\`\" | head -5");
    assert!(!read.is_refusal(), "{read:?}");
    let note = read.context.expect("the read gets a note");
    assert!(note.starts_with("Ran as asked") && !note.contains('\n'), "{note}");
    for moves in ["git checkout $'b'", "git branch $'b'", "git log --grep=\"branch \\`\"; git worktree add ../x"] {
        assert!(ask(&temp, moves).is_refusal(), "{moves}");
    }
}
