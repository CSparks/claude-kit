use hook_broker_log_gate::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_parity::{Report, compare, shell_reports, tool_call};
use serde_json::{json, Value};

const CONFIG: &str = "ids:\n  key: \"T\"\n";

fn bash(command: &str) -> serde_json::Value {
    tool_call("Bash", json!({ "command": command }))
}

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
fn follows_and_searches_are_refused_as_the_hook_refuses_them() {
    let cases = [
        bash("tail -F target/broker/logs/daemon-main.log | grep done"),
        bash("grep -n error target/broker/lanes/web/logs/*.log"),
        bash("cat target/broker/logs"),
        bash("Get-Content target/broker/logs/build-1.log -Wait"),
        bash("cat target/broker/logs/build-1.log"),
        bash("ls target/broker/logs"),
        bash("tail -f app.log"),
        bash("grep x target/broker/logs/daemon-a.log # claude-kit-ignore broker-log"),
        bash("echo \"unpaired && tail -f target/broker/logs/daemon-a.log"),
    ];
    let reports: Vec<Report> = cases.iter().map(agree).collect();
    assert_eq!(reports[0].javascript.status, 2);
    assert_eq!(reports[4].javascript.status, 0);
}

#[test]
fn an_ordinary_call_starts_nothing() {
    let repo = TempDir::new("logs");
    let call = json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "cargo check" } });
    TestCall::new(call).cwd(&repo.path("")).assert_within(CHECK, CHECK.budget()).expect("judged");
}
