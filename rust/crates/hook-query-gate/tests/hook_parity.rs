//! The port compared by hook-parity: the ready shell calls, and a refusal, a pass, a missing field, another tool and a
//! repo without `.ai/`.

use hook_parity::{check_cases, check_shell_hook, tool_call, Side};
use hook_query_gate::CHECK;
use serde_json::json;

#[test]
fn the_ready_shell_calls_end_as_the_javascript_does() {
    check_shell_hook(CHECK);
}

#[test]
fn the_kinds_of_call_end_as_the_javascript_does() {
    let reports = check_cases(
        CHECK,
        |_| {},
        &[
            tool_call("Bash", json!({ "command": "grep -rn PhysicsSim src/" })),
            tool_call("Bash", json!({ "command": "git status" })),
            tool_call("Bash", json!({})),
            tool_call("Write", json!({ "file_path": "a.rs", "content": "grep -rn x src/" })),
        ],
    );
    let statuses: Vec<i32> = reports.iter().map(|r| r.javascript.status).collect();
    assert_eq!(statuses, [2, 0, 0, 0]);
}

#[test]
fn a_repo_without_the_work_store_is_left_alone() {
    let bare = |side: &Side| std::fs::remove_dir_all(format!("{}/.ai", side.repo)).expect("the store folder");
    let reports = check_cases(CHECK, bare, &[tool_call("Bash", json!({ "command": "grep -rn PhysicsSim src/" }))]);
    assert_eq!(reports[0].javascript.status, 0);
}
