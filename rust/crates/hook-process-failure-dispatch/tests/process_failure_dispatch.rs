#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_process_failure_dispatch::CHECK;
use serde_json::json;
use stop_fixture::{agree, assistant, costs_little, tool, user};

fn capture() -> serde_json::Value {
    tool("c", "Bash", json!({ "command": "cap bug \"PROCESS FAILURE: lost the fact\"   --project claude-kit" }))
}

#[test]
fn it_blocks_and_passes_as_the_javascript_does() {
    let blocked = agree(CHECK, &[user("go"), capture(), assistant("Captured.")]);
    assert_eq!(blocked.javascript.status, 2);
    let dispatched = agree(CHECK, &[user("go"), capture(), tool("a", "Agent", json!({ "prompt": "fix it" }))]);
    assert_eq!(dispatched.javascript.status, 0);
    agree(CHECK, &[user("go"), tool("c", "Bash", json!({ "command": "git status" }))]);
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
