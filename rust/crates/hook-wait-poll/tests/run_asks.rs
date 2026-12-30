//! `builds --result` on a run that has not ended: an agent asks once (KIT-T2393).

use hook_core::testing::{TempDir, TestCall};
use hook_wait_poll::CHECK;
use serde_json::{json, Value};

fn repo() -> TempDir {
    let repo = TempDir::new("run-asks");
    repo.write(".ai/config.yml", "ids:\n  key: \"T\"\n");
    repo.write("state/.keep", "");
    // Enough of a repository for the hook to take this folder as its root.
    for (file, text) in [(".git/HEAD", "ref: refs/heads/main\n"), (".git/objects/.keep", ""), (".git/refs/.keep", "")] {
        repo.write(file, text);
    }
    repo.write("target/broker/runs/run-1-a.json", &record("running"));
    repo
}

fn record(status: &str) -> String {
    json!({ "id": "run-1-a", "status": status }).to_string()
}

/// The refusal for one `builds --result` call, `agent` empty for the main thread.
fn ask(repo: &TempDir, agent: &str) -> Option<String> {
    ask_with(repo, agent, "builds")
}

/// `ask` with the command `builds` is called by.
fn ask_with(repo: &TempDir, agent: &str, builds: &str) -> Option<String> {
    let mut payload: Value = json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Bash",
        "tool_input": { "command": format!("{builds} --result run-1-a") }, "cwd": repo.path("") });
    if !agent.is_empty() {
        payload["agent_id"] = agent.into();
    }
    let call = TestCall::new(payload).cwd(&repo.path("")).env("CLAUDE_KIT_TURN_STATE", &repo.path("state")).build();
    hook_core::judged(CHECK, &call).expect("judged").refusal
}

#[test]
fn a_second_ask_on_a_running_run_is_refused_in_one_line() {
    let repo = repo();
    assert_eq!(ask(&repo, "a1"), None);
    let refusal = ask(&repo, "a1").expect("refused");
    assert_eq!(refusal.trim().lines().count(), 1, "{refusal}");
    assert!(refusal.contains("run-1-a") && refusal.contains("orchestrator resumes you"), "{refusal}");
    assert_eq!(ask(&repo, "a2"), None, "each agent has its own ask");
    assert!(ask_with(&repo, "a2", "kit builds").is_some(), "one ask, however the command is called");
}

#[test]
fn an_ask_after_the_end_always_answers() {
    let repo = repo();
    assert_eq!(ask(&repo, "a1"), None);
    repo.write("target/broker/runs/run-1-a.json", &record("ended"));
    assert_eq!(ask(&repo, "a1"), None);
    assert_eq!(ask(&repo, "a1"), None);
}

#[test]
fn the_main_thread_is_not_counted() {
    let repo = repo();
    assert_eq!(ask(&repo, ""), None);
    assert_eq!(ask(&repo, ""), None);
}
