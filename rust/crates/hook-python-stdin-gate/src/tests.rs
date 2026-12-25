use hook_core::testing::TestCall;
use serde_json::json;

use super::CHECK;

fn shell(command: &str) -> TestCall {
    TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } }))
}

#[test]
fn an_ordinary_command_passes_within_its_budget_and_starts_nothing() {
    for command in ["git status", "cargo test -p hook-query-gate", "python x.py"] {
        let answer = shell(command).assert_within(CHECK, CHECK.budget()).expect("verdict");
        assert!(!answer.is_refusal(), "{command}");
    }
}

#[test]
fn a_python_with_an_empty_heredoc_is_refused_on_windows() {
    let answer = shell("python <<'EOF'\nEOF").env("OS", "Windows_NT").run(CHECK).expect("verdict");
    assert_eq!(answer.is_refusal(), cfg!(windows));
}
