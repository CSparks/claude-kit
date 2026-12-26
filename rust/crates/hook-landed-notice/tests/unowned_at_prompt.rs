//! A typed prompt carries the framework files an ended agent left uncommitted (KIT-T2378). The port alone.

use hook_core::testing::{TempDir, TestCall};
use hook_landed_notice::CHECK;
use serde_json::json;

fn git(dir: &str, args: &[&str]) {
    let mut all = vec!["-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    all.extend_from_slice(args);
    let done = std::process::Command::new("git").args(all).output().unwrap();
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

#[test]
fn a_prompt_names_an_ended_agents_uncommitted_framework_file() {
    let temp = TempDir::new("landed-unowned");
    temp.write("game/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    temp.write("rapid-game/src/a.rs", "fn a() {}\n");
    let (game, framework) = (temp.path("game"), temp.path("rapid-game"));
    git(&game, &["init", "-q", "-b", "main"]);
    for args in [&["init", "-q", "-b", "main"][..], &["add", "."], &["commit", "-q", "-m", "seed"], &["update-ref", "refs/remotes/origin/main", "HEAD"]] {
        git(&framework, args);
    }
    temp.write("rapid-game/src/a.rs", "fn a() { 2 }\n");
    temp.write("registry.json", &json!({ "projects": { "rapid-game": framework }, "excluded": [] }).to_string());
    let edit = json!({ "type": "tool_use", "name": "Edit", "input": { "file_path": temp.path("rapid-game/src/a.rs"), "new_string": "fn a() { 2 }\n" } });
    let ended = json!({ "type": "tool_use", "name": "SubagentHandback", "input": { "message": "done" } });
    let rows: String = [edit, ended]
        .map(|block| format!("{}\n", json!({ "type": "assistant", "timestamp": "2026-06-15T09:00:00.000Z", "message": { "content": [block] } })))
        .concat();
    temp.write("t/subagents/agent-aaaa1111.jsonl", &rows);
    temp.write("t.jsonl", "");

    let payload = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "live", "prompt": "go on", "cwd": game, "transcript_path": temp.path("t.jsonl") });
    let system = |name: &str| std::env::var(name).unwrap_or_default();
    let answer = TestCall::new(payload)
        .cwd(&game)
        .env("PATH", &system("PATH"))
        .env("SystemRoot", &system("SystemRoot"))
        .env("HOME", &temp.path("home"))
        .env("USERPROFILE", &temp.path("home"))
        .env("CLAUDE_KIT_REGISTRY", &temp.path("registry.json"))
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
        .kit_root(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
        .now_ms(1_800_000_000_000)
        .run(CHECK)
        .expect("the check runs");
    let said = format!("{answer:?}");
    assert!(said.contains("agent aaaa1111") && said.contains("src/a.rs"), "{said}");
}
