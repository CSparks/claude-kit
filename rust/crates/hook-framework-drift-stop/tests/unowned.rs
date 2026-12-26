//! Framework files of an agent that was let go are named at the next prompt, once (KIT-T2378).

use hook_core::testing::{TempDir, TestCall};
use hook_framework_drift_stop::unowned_notice;
use serde_json::{json, Value};

fn git(dir: &str, args: &[&str]) {
    let mut all = vec!["-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    all.extend_from_slice(args);
    let done = std::process::Command::new("git").args(all).output().unwrap();
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

fn assistant(content: Value) -> String {
    format!("{}\n", json!({ "type": "assistant", "timestamp": "2026-06-15T09:00:00.000Z", "message": { "content": content } }))
}

/// A registered framework checkout where the agent `aaaa1111` edited `src/a.rs` and has not committed it.
fn world(temp: &TempDir, ended: bool) {
    temp.write("game/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    temp.write("rapid-game/src/a.rs", "fn a() {}\n");
    let framework = temp.path("rapid-game");
    for args in [&["init", "-q", "-b", "main"][..], &["add", "."], &["commit", "-q", "-m", "seed"], &["update-ref", "refs/remotes/origin/main", "HEAD"]] {
        git(&framework, args);
    }
    temp.write("rapid-game/src/a.rs", "fn a() { 2 }\n");
    temp.write("registry.json", &json!({ "projects": { "rapid-game": framework }, "excluded": [] }).to_string());
    let mut rows = assistant(json!([{ "type": "tool_use", "name": "Edit",
        "input": { "file_path": temp.path("rapid-game/src/a.rs"), "new_string": "fn a() { 2 }\n" } }]));
    if ended {
        rows += &assistant(json!([{ "type": "tool_use", "name": "SubagentHandback", "input": { "message": "done" } }]));
    }
    temp.write("t/subagents/agent-aaaa1111.jsonl", &rows);
    temp.write("t.jsonl", "");
}

fn prompt(temp: &TempDir) -> Option<String> {
    prompt_with_time(temp, true)
}

fn prompt_with_time(temp: &TempDir, in_time: bool) -> Option<String> {
    let payload = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "live", "prompt": "go on",
        "cwd": temp.path("game"), "transcript_path": temp.path("t.jsonl") });
    let system = |name: &str| std::env::var(name).unwrap_or_default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let mut call = TestCall::new(payload)
        .cwd(&temp.path("game"))
        .env("PATH", &system("PATH"))
        .env("SystemRoot", &system("SystemRoot"))
        .env("HOME", &temp.path("home"))
        .env("USERPROFILE", &temp.path("home"))
        .env("CLAUDE_KIT_REGISTRY", &temp.path("registry.json"))
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
        .env("TMPDIR", &temp.path("tmp"))
        .env("TEMP", &temp.path("tmp"))
        .kit_root(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
        .now_ms(now)
        .build();
    if !in_time {
        call.deadline = std::time::Instant::now();
    }
    unowned_notice(&call)
}

#[test]
fn a_prompt_out_of_time_leaves_the_files_to_be_named_by_the_next() {
    let temp = TempDir::new("unowned-late");
    world(&temp, true);
    assert_eq!(prompt_with_time(&temp, false), None);
    assert!(prompt(&temp).is_some_and(|said| said.contains("src/a.rs")));
}

/// Git is asked per checkout, and about nothing already looked at: once named, a broken checkout is never read again.
#[test]
fn a_prompt_after_the_notice_asks_git_nothing() {
    let temp = TempDir::new("unowned-quiet");
    world(&temp, true);
    assert!(prompt(&temp).is_some());
    temp.write("rapid-game/.git/index", "damaged");
    temp.write("registry.json", "not json");
    assert_eq!(prompt(&temp), None);
}

/// The writer ended with its own queued job on the crate of the file; then the job ends.
#[test]
fn an_ended_writer_holds_its_file_until_its_queued_run_ends() {
    let temp = TempDir::new("unowned-run");
    world(&temp, true);
    temp.write("rapid-game/Cargo.toml", "[package]\nname = \"rg-a\"\n");
    let job = json!({ "id": "j-1", "agent": "aaaa1111", "commands": ["cargo test -p rg-a --test a"] });
    temp.write("game/target/broker/queue/j-1.json", &job.to_string());
    assert_eq!(prompt(&temp), None);
    temp.write("game/target/broker/finished.log", "2026-06-15T09:30:00.000Z j-1 failed agent=aaaa1111 ticket=-\n");
    let said = prompt(&temp).expect("named once the run ended");
    assert!(said.contains("src/a.rs") && said.contains("its run j-1 ended: failed"), "{said}");
}

#[test]
fn a_queued_run_that_names_another_crate_holds_nothing() {
    let temp = TempDir::new("unowned-other-run");
    world(&temp, true);
    temp.write("rapid-game/Cargo.toml", "[package]\nname = \"rg-a\"\n");
    let job = json!({ "id": "j-1", "agent": "aaaa1111", "commands": ["cargo test -p rg-b"] });
    temp.write("game/target/broker/queue/j-1.json", &job.to_string());
    assert!(prompt(&temp).is_some_and(|said| said.contains("src/a.rs") && !said.contains("its run")));
}

fn send(to: &str, message: &str) -> String {
    assistant(json!([{ "type": "tool_use", "name": "SendMessage", "input": { "to": to, "message": message } }]))
}

#[test]
fn an_ended_agents_uncommitted_files_are_named_once() {
    let temp = TempDir::new("unowned-ended");
    world(&temp, true);
    let told = prompt(&temp).expect("a notice");
    assert!(told.contains("agent aaaa1111") && told.contains("src/a.rs"), "{told}");
    assert_eq!(prompt(&temp), None);
}

#[test]
fn a_running_agent_holds_its_files_until_it_is_told_to_hold() {
    let temp = TempDir::new("unowned-held");
    world(&temp, false);
    assert_eq!(prompt(&temp), None);
    temp.write("t.jsonl", &send("aaaa1111", "Use the existing helper; do not stop to ask."));
    assert_eq!(prompt(&temp), None);
    temp.write("t.jsonl", &send("aaaa1111", "Hold the storefront work. The doors come first."));
    assert!(prompt(&temp).is_some_and(|told| told.contains("src/a.rs")));
}
