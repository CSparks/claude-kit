//! A leading tilde in a file operand is the home folder, as the shell reads it (KIT-T2745).

use hook_core::testing::{TempDir, TestCall};
use hook_core::Answer;
use hook_query_gate::JUDGE;
use serde_json::json;

fn asked(name: &str, command: &str, home: &str) -> Answer {
    let temp = TempDir::new(name);
    let repo = env!("CARGO_MANIFEST_DIR");
    let call = TestCall::new(json!({
        "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "S1", "agent_id": "a", "cwd": repo,
        "tool_input": { "command": command },
    }))
    .cwd(repo)
    .env("HOME", home)
    .env("USERPROFILE", home)
    .env("CLAUDE_KIT_SEARCH_LOG_DIR", &temp.path("log"))
    .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
    .kit_root("/k");
    call.run(JUDGE).expect("never a fault")
}

#[test]
fn a_home_file_outside_every_repository_passes() {
    let home = if cfg!(windows) { "C:\\Users\\nobody-here" } else { "/home/nobody-here" };
    for command in ["tail -n 3 ~/.claude/build-sweep.log", "cd src && cat ~/notes.txt"] {
        let answer = asked("home-outside", command, home);
        assert!(!answer.is_refusal(), "{command}: {answer:?}");
    }
}

#[test]
fn a_home_inside_the_repository_is_judged_by_its_real_path_and_a_quoted_tilde_is_a_folder() {
    let home = env!("CARGO_MANIFEST_DIR");
    let told = asked("home-inside", "cd src && tail -n 3 ~/src/gate.rs", home).refusal.expect("refused");
    assert!(!told.contains("src/~"), "{told}");
    assert!(asked("home-quoted", "tail -n 3 \"~/src/gate.rs\"", "/home/nobody-here").is_refusal());
}
