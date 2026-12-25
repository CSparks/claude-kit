use hook_broker_wait_gate::{CHECK, RELEASE};
use hook_core::testing::{TempDir, TestCall};
use hook_parity::{Pair, Report, compare, shell_reports, tool_call};
use serde_json::{json, Value};

const CONFIG: &str = "ids:\n  key: \"T\"\n";

fn agent_call(command: &str, extra: Value) -> Value {
    let mut call = tool_call("Bash", json!({ "command": command }));
    call["agent_id"] = json!("a1");
    if let Value::Object(extra) = extra {
        extra.into_iter().for_each(|(key, value)| call["tool_input"][key] = value);
    }
    call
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
fn every_way_of_waiting_is_judged_as_the_hook_judges_it() {
    let background = json!({ "run_in_background": true });
    let cases = [
        agent_call("cargo test", background.clone()),
        agent_call("cmake --build out", background),
        agent_call("ls", json!({ "timeout": 600000 })),
        agent_call("node scripts/broker/watch.mjs --root .", json!({})),
        agent_call("node scripts/broker/broker.mjs watch", json!({})),
        agent_call("node scripts/broker/submit.mjs --wait x", json!({})),
        agent_call("node scripts/broker/wait.mjs j-1a-2b --timeout 900", json!({})),
        agent_call("sleep 30", json!({})),
        agent_call("sleep 2", json!({})),
        agent_call("while true; do ls target/broker; sleep 1; done", json!({})),
        agent_call("cat x | while read l; do echo $l; done; ls target/broker", json!({})),
        agent_call("Start-Sleep -Milliseconds 20000", json!({})),
        agent_call("timeout /t 30", json!({})),
        agent_call("t notes T-1 \"sleep 500 and tail -f target/broker\"", json!({})),
        tool_call("Bash", json!({ "command": "sleep 500" })),
    ];
    let reports: Vec<Report> = cases.iter().map(agree).collect();
    assert_eq!(reports[0].javascript.status, 2);
    assert_eq!(reports[14].javascript.status, 0);
}

#[test]
fn a_second_wait_and_a_repeated_submit_are_refused_and_a_release_forgets() {
    let pair = Pair::new(|side| side.write("repo/.ai/config.yml", CONFIG));
    let wait = agent_call("node scripts/broker/wait.mjs j-1a-2b", json!({}));
    let submit = agent_call("node scripts/broker/submit.mjs < job.json", json!({}));
    let statuses: Vec<i32> = [&wait, &submit, &wait, &submit].iter().map(|c| step(&pair, c)).collect();
    assert_eq!(statuses, [0, 0, 2, 2]);
    for call in [&wait, &submit] {
        let mut failed = call.clone();
        failed["hook_event_name"] = json!("PostToolUseFailure");
        failed["error"] = json!("node: Cannot find module 'x'");
        let report = pair.compare(RELEASE, |side| in_fixture(&failed, &side.repo));
        assert!(report.verdict.as_ref().err().is_none_or(|why| !unless_state_file(why)), "{:?}", report.verdict);
    }
    assert_eq!([step(&pair, &wait), step(&pair, &submit)], [0, 0]);
}

fn in_fixture(call: &Value, repo: &str) -> Value {
    let mut payload = call.clone();
    payload["session_id"] = json!("parity");
    payload["cwd"] = json!(repo);
    payload
}

/// The text of the agent's wait state in one fixture, whose state folder is beside its repo.
fn state_of(pair: &Pair, side: usize) -> Option<String> {
    let states = std::path::Path::new(&pair.sides[side].repo).parent()?.join("state");
    let entries = std::fs::read_dir(states).ok()?;
    let held = entries.flatten().map(|e| e.path()).find(|p| p.to_string_lossy().contains(".brokerwait-"))?;
    std::fs::read_to_string(held).ok()
}

fn step(pair: &Pair, call: &Value) -> i32 {
    let report = pair.compare(CHECK, |side| in_fixture(call, &side.repo));
    assert!(report.verdict.as_ref().err().is_none_or(|why| !unless_state_file(why)), "{:?}", report.verdict);
    assert_eq!(state_of(pair, 1), state_of(pair, 0), "{call}");
    report.javascript.status
}

#[test]
fn an_ordinary_call_starts_nothing() {
    let repo = TempDir::new("waits");
    repo.write(".ai/config.yml", CONFIG);
    let call = json!({ "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": "a1", "tool_name": "Bash", "tool_input": { "command": "cargo check 2>&1 | tail -5" } });
    TestCall::new(call).cwd(&repo.path("")).env("CLAUDE_KIT_TURN_STATE", &repo.path("state")).assert_within(CHECK, CHECK.budget()).expect("judged");
}
