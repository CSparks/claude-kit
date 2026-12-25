//! A Write over a tracked file the agent has not read since its context was compacted is refused (KIT-T2336).

use hook_core::testing::{TempDir, TestCall};
use hook_pre_write::CHECK;
use serde_json::{json, Value};

const HELD: &str = "export const A = 1;\nexport const B = 2;\nexport const C = 3;\n";
const NEW: &str = "export const Z = 1;\n";

fn git(repo: &str, args: &[&str]) {
    assert!(std::process::Command::new("git").arg("-C").arg(repo).args(args).status().expect("git").success());
}

/// A repo with `src/held.js` in its index and `src/loose.js` outside it.
fn repo(temp: &TempDir) {
    temp.write("repo/.ai/config.yml", "");
    temp.write("repo/src/held.js", HELD);
    let repo = temp.path("repo");
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "src/held.js"]);
    temp.write("repo/src/loose.js", HELD);
}

fn boundary() -> Value {
    json!({ "type": "system", "subtype": "compact_boundary", "content": "Conversation compacted" })
}

fn tool(name: &str, file: &str) -> Value {
    json!({ "type": "assistant", "message": { "role": "assistant", "content": [{ "type": "tool_use", "id": "t", "name": name, "input": { "file_path": file } }] } })
}

fn lines(entries: &[Value]) -> String {
    entries.iter().map(|entry| format!("{entry}\n")).collect()
}

fn call(temp: &TempDir, tool: &str, rel: &str, input: Value, agent: Option<&str>) -> TestCall {
    let repo = temp.path("repo");
    let mut input = input;
    input["file_path"] = Value::from(temp.path(&format!("repo/{rel}")));
    let mut payload = json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "session_id": "s", "transcript_path": temp.path("s.jsonl"), "tool_input": input });
    if let Some(agent) = agent {
        payload["agent_id"] = Value::from(agent);
    }
    let mut call = TestCall::new(payload).cwd(&repo);
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Ok(value) = std::env::var(name) {
            call = call.env(name, &value);
        }
    }
    call.env("CLAUDE_KIT_TURN_STATE", &temp.path("state")).env("USERPROFILE", &temp.path("home")).env("HOME", &temp.path("home"))
}

fn refusal(temp: &TempDir, rel: &str, agent: Option<&str>) -> Option<String> {
    call(temp, "Write", rel, json!({ "content": NEW }), agent).run(CHECK).unwrap().refusal
}

#[test]
fn an_unread_tracked_file_is_not_replaced_after_a_compaction() {
    let temp = TempDir::new("pre-write-unread");
    repo(&temp);
    let held = temp.path("repo/src/held.js");
    temp.write("s.jsonl", &lines(&[tool("Read", &held), boundary(), tool("Write", &held), tool("Edit", &held)]));
    let said = refusal(&temp, "src/held.js", None).expect("refused");
    assert!(said.contains("tracked") && said.contains("3 lines") && said.contains("unread-overwrite"), "{said}");
    let answer = call(&temp, "Write", "src/held.js", json!({ "content": NEW }), None).assert_within(CHECK, CHECK.budget()).unwrap();
    assert!(answer.is_refusal());
}

#[test]
fn a_fresh_read_lets_the_write_pass_however_the_path_is_spelled() {
    let temp = TempDir::new("pre-write-reread");
    repo(&temp);
    let held = temp.path("repo/src/held.js").replace('\\', "/");
    let other = if cfg!(windows) { held.replace('/', "\\").to_uppercase() } else { held.clone() };
    for spelled in [held, other] {
        temp.write("s.jsonl", &lines(&[boundary(), tool("Read", &spelled)]));
        assert_eq!(refusal(&temp, "src/held.js", None), None, "{spelled}");
    }
}

#[test]
fn every_other_write_passes() {
    let temp = TempDir::new("pre-write-other");
    repo(&temp);
    assert_eq!(refusal(&temp, "src/held.js", None), None, "no transcript");
    temp.write("s.jsonl", &lines(&[tool("Bash", "x")]));
    assert_eq!(refusal(&temp, "src/held.js", None), None, "never compacted");
    temp.write("s.jsonl", &lines(&[boundary()]));
    assert_eq!(refusal(&temp, "src/loose.js", None), None, "untracked");
    assert_eq!(refusal(&temp, "src/new.js", None), None, "new path");
    let edit = json!({ "old_string": "A = 1", "new_string": "A = 2" });
    assert_eq!(call(&temp, "Edit", "src/held.js", edit, None).run(CHECK).unwrap().refusal, None, "edit");
    let replay = call(&temp, "Write", "src/held.js", json!({ "content": NEW }), None).env("CLAUDE_KIT_BROKER_GATE", "1");
    assert_eq!(replay.run(CHECK).unwrap().refusal, None, "broker gate");
}

#[test]
fn a_subagent_is_judged_by_its_own_transcript() {
    let temp = TempDir::new("pre-write-subagent");
    repo(&temp);
    let held = temp.path("repo/src/held.js");
    temp.write("s.jsonl", &lines(&[boundary(), tool("Read", &held)]));
    temp.write("s/subagents/agent-a1.jsonl", &lines(&[boundary()]));
    assert!(refusal(&temp, "src/held.js", Some("a1")).is_some());
    temp.write("s/subagents/agent-a1.jsonl", &lines(&[tool("Bash", "x")]));
    assert_eq!(refusal(&temp, "src/held.js", Some("a1")), None);
}

/// A transcript found clear of boundaries is walked only past that length, so a later boundary still counts.
#[test]
fn a_boundary_appended_after_a_clear_walk_is_seen() {
    let temp = TempDir::new("pre-write-append");
    repo(&temp);
    let mut held = lines(&[tool("Bash", "x")]);
    temp.write("s.jsonl", &held);
    assert_eq!(refusal(&temp, "src/held.js", None), None);
    held.push_str(&lines(&[boundary()]));
    temp.write("s.jsonl", &held);
    assert!(refusal(&temp, "src/held.js", None).is_some());
}

/// Lines longer than one read of the file, and a message that quotes the boundary.
#[test]
fn a_long_transcript_is_walked_back_to_the_boundary() {
    let temp = TempDir::new("pre-write-walk");
    repo(&temp);
    let held = temp.path("repo/src/held.js");
    let long = json!({ "type": "user", "message": { "role": "user", "content": "x".repeat(700_000) } });
    let quoted = json!({ "type": "user", "message": { "role": "user", "content": boundary().to_string() } });
    temp.write("s.jsonl", &lines(&[boundary(), tool("Read", &held), long.clone(), quoted.clone(), long.clone()]));
    assert_eq!(refusal(&temp, "src/held.js", None), None);
    temp.write("s.jsonl", &lines(&[tool("Read", &held), long.clone(), boundary(), quoted, long]));
    assert!(refusal(&temp, "src/held.js", None).is_some());
}
