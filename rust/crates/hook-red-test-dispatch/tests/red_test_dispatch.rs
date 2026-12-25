#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_red_test_dispatch::CHECK;
use serde_json::json;
use stop_fixture::{agree, assistant, costs_little, tool, user};

#[test]
fn it_blocks_and_passes_as_the_javascript_does() {
    let blocked = agree(CHECK, &[user("go"), assistant("3 tests failed in the parser.")]);
    assert_eq!(blocked.javascript.status, 2);
    let captured = agree(CHECK, &[user("go"), tool("c", "Bash", json!({ "command": "ls; cap bug 'the reader test fails'" })), assistant("Noted.")]);
    assert_eq!(captured.javascript.status, 2);
    for reply in ["The fix agent for the failing test is already running.", "All tests pass.", "One test fails.\n// claude-kit-ignore-line red-test-dispatch"] {
        agree(CHECK, &[user("go"), assistant(reply)]);
    }
    agree(CHECK, &[user("go"), tool("a", "Agent", json!({ "prompt": "fix" })), assistant("2 tests failed.")]);
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
