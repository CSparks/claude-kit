use hook_broker_agent_tag::CHECK;
use hook_core::testing::TestCall;
use hook_parity::{check_cases, check_shell_hook, tool_call};
use serde_json::json;

fn agent_call(command: &str) -> serde_json::Value {
    let mut call = tool_call("Bash", json!({ "command": command, "description": "d" }));
    call["agent_id"] = json!("a1");
    call
}

#[test]
fn the_changed_input_matches_the_hook() {
    let cases = [
        agent_call("node scripts/broker/wait.mjs j-1-2"),
        agent_call("node \"C:/kit/scripts/broker/wait.mjs\" j-1-2 --timeout 40"),
        agent_call("node scripts/broker/wait.mjs j-1-2 --timeout 900 --agent z"),
        agent_call("node scripts/broker/wait.mjs j-1-2 --timeout nope --tool-timeout 5"),
        agent_call("node scripts/broker/submit.mjs < job.json"),
        agent_call("node scripts/broker/watch.mjs --root . && node scripts/broker/broker.mjs status"),
        agent_call("node wait.mjsx j-1-2"),
        tool_call("Bash", json!({ "command": "node scripts/broker/wait.mjs j-1-2" })),
    ];
    let reports = check_cases(CHECK, |_| {}, &cases);
    assert!(reports[0].javascript.stdout.contains("--agent a1 --timeout 170 --tool-timeout 180"), "{}", reports[0].javascript.stdout);
}

#[test]
fn the_ready_shell_calls_agree() {
    check_shell_hook(CHECK);
}

#[test]
fn an_ordinary_call_starts_nothing() {
    let call = json!({ "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": "a1", "tool_name": "Bash", "tool_input": { "command": "cargo check" } });
    TestCall::new(call).assert_within(CHECK, CHECK.budget()).expect("judged");
}
