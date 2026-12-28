//! The port and hooks/handback-directive.mjs where a killed worker left a ticket open, and what an ordinary prompt costs.

use std::time::{SystemTime, UNIX_EPOCH};

use hook_core::testing::{TempDir, TestCall};
use hook_handback_directive::CHECK;
use hook_parity::{kit_root, Pair};
use serde_json::json;

const CONFIG: &str = "ids:\n  key: \"KIT\"\n";

#[test]
fn the_port_says_what_the_hook_says() {
    // Only a recent row is listed, by the machine's clock in both hooks.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_millis() as i64;
    let at = kit_base::iso_time::iso_string(now - 3_600_000);
    let row = json!({ "ts": at, "firstSeen": at, "id": "abc123", "scope": "implementer", "status": "killed", "task": "work", "tickets": ["KIT-T1"] });
    let pair = Pair::new(|side| {
        side.write("repo/.ai/config.yml", CONFIG);
        side.write("repo/.ai/tickets/KIT-T1-x.md", "---\nid: KIT-T1\nstatus: doing\n---\n");
        side.write("repo/.ai/agents.jsonl", &format!("{row}\n"));
        let script = format!("{}/scripts/hydrate-db.mjs", kit_root());
        let db = format!("{}/kit.sqlite", side.dir);
        let ran = std::process::Command::new("node").args([script.as_str(), "--root", side.repo.as_str(), "--db", db.as_str()]).output().expect("node");
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    });
    let report = pair.compare(CHECK, |side| json!({ "hook_event_name": "UserPromptSubmit", "session_id": "parity", "cwd": side.repo, "prompt": "where are we?" }));
    assert!(report.javascript.stdout.contains("left work open"), "the case meant to speak does: {:?}", report.javascript);
    assert_eq!(report.rust.stdout, report.javascript.stdout);
    assert_eq!(report.rust.status, report.javascript.status);
}

#[test]
fn a_worker_that_died_without_a_stop_is_marked_and_reported() {
    let repo = TempDir::new("handback-died");
    repo.write("repo/.ai/config.yml", CONFIG);
    repo.write("repo/.ai/tickets/KIT-T1-x.md", "---\nid: KIT-T1\nstatus: doing\n---\n");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_millis() as i64;
    let at = kit_base::iso_time::iso_string(now - 3_600_000);
    let row = json!({ "ts": at, "firstSeen": at, "id": "abc123", "scope": "implementer", "status": "in-flight", "task": "work", "tickets": ["KIT-T1"] });
    repo.write("repo/.ai/agents.jsonl", &format!("{row}\n"));
    let limit = json!({ "type": "assistant", "isApiErrorMessage": true, "error": "rate_limit", "timestamp": at });
    repo.write("home/projects/p/s/subagents/agent-abc123.jsonl", &format!("{limit}\n"));
    let made = kit_base::exec::git_try(&["init", "-q"], &repo.path("repo"), &kit_base::Env::from_process());
    assert!(made.ok, "{}", made.out);
    let script = format!("{}/scripts/hydrate-db.mjs", kit_root());
    let db = repo.path("kit.sqlite");
    let ran = std::process::Command::new("node").args([script.as_str(), "--root", repo.path("repo").as_str(), "--db", db.as_str()]).output().expect("node");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    let event = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "died", "prompt": "hello" });
    let home = repo.path("home");
    let call = TestCall::new(event).cwd(&repo.path("repo")).kit_root(&kit_root()).env("CLAUDE_HOME", &home).env("HOME", &home);
    let call = call.env("USERPROFILE", &home).env("CLAUDE_KIT_DB", &db).now_ms(now);
    let answer = call.run(CHECK).expect("the check runs");
    let roster = std::fs::read_to_string(repo.path("repo/.ai/agents.jsonl")).expect("the roster");
    assert!(roster.contains(r#""status":"killed""#), "{roster}");
    assert!(format!("{answer:?}").contains("left work open"), "{answer:?}");
}

#[test]
fn a_prompt_with_no_ended_worker_starts_no_program() {
    let repo = TempDir::new("handback");
    repo.write("repo/.ai/config.yml", CONFIG);
    let made = kit_base::exec::git_try(&["init", "-q"], &repo.path("repo"), &kit_base::Env::from_process());
    assert!(made.ok, "{}", made.out);
    let event = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s1", "prompt": "hello" });
    let call = TestCall::new(event).cwd(&repo.path("repo")).kit_root(&kit_root()).env("CLAUDE_HOME", &repo.path("home"));
    call.assert_within(CHECK, CHECK.budget()).expect("the check runs");
}

#[test]
fn a_prompt_with_a_worker_in_flight_starts_no_program() {
    let repo = TempDir::new("handback-live");
    repo.write("repo/.ai/config.yml", CONFIG);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_millis() as i64;
    let at = kit_base::iso_time::iso_string(now - 60_000);
    let row = json!({ "ts": at, "firstSeen": at, "id": "live1", "scope": "implementer", "status": "running", "task": "work", "tickets": ["KIT-T1"] });
    repo.write("repo/.ai/agents.jsonl", &format!("{row}\n"));
    let made = kit_base::exec::git_try(&["init", "-q"], &repo.path("repo"), &kit_base::Env::from_process());
    assert!(made.ok, "{}", made.out);
    let event = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s1", "prompt": "hello" });
    let call = TestCall::new(event).cwd(&repo.path("repo")).kit_root(&kit_root()).env("CLAUDE_HOME", &repo.path("home"));
    call.assert_within(CHECK, CHECK.budget()).expect("the check runs");
}
