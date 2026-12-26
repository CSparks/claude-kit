use hook_build_wrap::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_parity::{Report, compare, shell_reports, tool_call};
use serde_json::{json, Value};

const CONFIG: &str = "ids:\n  key: \"T\"\n";

/// A difference in a state file alone passes: its name holds each fixture's own path, which the comparison does not blank,
/// and the launcher alone records a refused call there. Status and both texts are compared before any file.
fn unless_state_file(why: &str) -> bool {
    !why.contains(" differs: state/")
}

fn agree(call: &Value) -> Report {
    let report = compare(CHECK, |side| side.write("repo/.ai/config.yml", CONFIG), |side| {
        let mut payload = call.clone();
        payload["session_id"] = json!("parity");
        payload["cwd"] = json!(side.repo);
        payload
    });
    if let Err(why) = &report.verdict {
        assert!(!unless_state_file(why), "{call}: {why}");
    }
    report
}

#[test]
fn the_ready_shell_calls_agree() {
    let differing: Vec<String> = shell_reports(CHECK)
        .into_iter()
        .filter_map(|(name, _, report)| report.verdict.err().filter(|why| unless_state_file(why)).map(|why| format!("{name}: {why}")))
        .collect();
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}

#[test]
fn the_refusals_match_the_hook_to_the_letter() {
    let background = json!({ "command": "cargo build", "run_in_background": true });
    let mut agent = tool_call("Bash", json!({ "command": "cargo test -p x racing" }));
    agent["agent_id"] = json!("a1");
    let reports: Vec<Report> = [
        tool_call("Bash", json!({ "command": "cargo build" })),
        agent,
        tool_call("PowerShell", json!({ "command": "cargo check" })),
        tool_call("Bash", json!({ "command": "builds --wait src/a.rs" })),
        tool_call("Bash", json!({ "command": "cargo build && git status" })),
        tool_call("Bash", json!({ "command": "git -C x status && cargo build" })),
        tool_call("Bash", json!({ "command": "git stash && cargo build && git stash pop" })),
        tool_call("Bash", background),
        tool_call("Bash", json!({ "command": "ls -la" })),
    ]
    .iter()
    .map(agree)
    .collect();
    assert_eq!(reports[0].javascript.status, 2);
    assert!(reports[4].javascript.stderr.contains("Call 2"), "{}", reports[4].javascript.stderr);
    assert_eq!(reports[7].javascript.status, 0);
}

#[test]
fn an_ordinary_call_starts_nothing() {
    let repo = TempDir::new("wrap");
    let call = json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "cd src && ls -la | head" } });
    TestCall::new(call).cwd(&repo.path("")).assert_within(CHECK, CHECK.budget()).expect("judged");
}
