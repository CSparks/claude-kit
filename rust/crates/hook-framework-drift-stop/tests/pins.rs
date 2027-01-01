//! A stop is held for a submodule pin this session moved and left uncommitted (KIT-T2373). The port alone.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Budget;
use hook_framework_drift_stop::CHECK;
use kit_base::Env;
use kit_store::frameworks::turn_writes::record_submodule_activity;
use serde_json::json;
use tree_changes::turns_of;

fn git(dir: &str, args: &[&str]) {
    let mut all = vec!["-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "protocol.file.allow=always"];
    all.extend_from_slice(args);
    let done = std::process::Command::new("git").args(all).output().unwrap();
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

/// A project `game` holding the submodule `rapid-game`, both committed.
fn world(temp: &TempDir) -> (String, String) {
    for repo in ["framework", "game"] {
        temp.write(&format!("{repo}/a.rs"), "fn a() {}\n");
        let dir = temp.path(repo);
        git(&dir, &["init", "-q", "-b", "main"]);
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-q", "-m", "seed"]);
    }
    temp.write("game/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    temp.write("t.jsonl", "");
    let game = temp.path("game");
    git(&game, &["submodule", "add", "-q", &temp.path("framework"), "rapid-game"]);
    git(&game, &["commit", "-q", "-am", "pin"]);
    let sub = format!("{game}/rapid-game");
    (game, sub)
}

fn stop(temp: &TempDir, game: &str, session: &str) -> TestCall {
    let payload = json!({ "hook_event_name": "Stop", "session_id": session, "cwd": game, "transcript_path": temp.path("t.jsonl") });
    let system = |name: &str| std::env::var(name).unwrap_or_default();
    TestCall::new(payload)
        .cwd(game)
        .env("PATH", &system("PATH"))
        .env("HOME", &temp.path("home"))
        .env("USERPROFILE", &temp.path("home"))
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
}

fn touched(temp: &TempDir, game: &str, sub: &str, session: &str) {
    let call = stop(temp, game, session).build();
    record_submodule_activity(&turns_of(&call), sub, session, &Env::from_process());
}

/// An agent of the session edited `file`; `report` is its hand-back, None while it runs.
fn agent(temp: &TempDir, id: &str, file: &str, report: Option<&str>) {
    let row = |block: serde_json::Value| {
        let entry = json!({ "type": "assistant", "timestamp": "2026-06-15T09:00:00.000Z", "message": { "content": [block] } });
        format!("{entry}\n")
    };
    let mut rows = row(json!({ "type": "tool_use", "name": "Edit", "input": { "file_path": file, "new_string": "x" } }));
    if let Some(report) = report {
        rows += &row(json!({ "type": "tool_use", "name": "SubagentHandback", "input": { "message": report } }));
    }
    temp.write(&format!("t/subagents/agent-{id}.jsonl"), &rows);
}

/// A moved pin of session `mover`, and the stop's answer once `scene` has set out the agents.
fn stop_beside(scene: impl Fn(&TempDir, &str)) -> hook_core::Answer {
    let temp = TempDir::new("drift-pins-agents");
    std::fs::create_dir_all(temp.path("home")).unwrap();
    let (game, sub) = world(&temp);
    touched(&temp, &game, &sub, "mover");
    temp.write("game/rapid-game/a.rs", "fn a() { 2 }\n");
    git(&sub, &["commit", "-q", "-am", "work"]);
    // Agents name a file by its long path; the temp folder's may be a short one.
    scene(&temp, &kit_base::jspath::realpath(&sub).unwrap().replace('\\', "/"));
    // The transcripts carry the machine's time.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    stop(&temp, &game, "mover").now_ms(now).run(CHECK).unwrap()
}

#[test]
fn a_moved_pin_waits_for_the_session_s_agents_that_still_run_in_the_submodule() {
    let running = stop_beside(|temp, sub| {
        agent(temp, "aaaa1111", &format!("{sub}/a.rs"), Some("done"));
        agent(temp, "bbbb2222", &format!("{sub}/a.rs"), None);
    });
    assert!(!running.is_refusal() && running.notes.contains("bbbb2222"), "{running:?}");
}

#[test]
fn a_moved_pin_is_held_when_no_agent_runs_in_the_submodule() {
    let ended = stop_beside(|temp, sub| agent(temp, "aaaa1111", &format!("{sub}/a.rs"), Some("done")));
    assert!(ended.is_refusal(), "ended: {ended:?}");
    let killed = stop_beside(|temp, sub| {
        agent(temp, "aaaa1111", &format!("{sub}/a.rs"), None);
        let row = json!({ "id": "aaaa1111", "status": "killed", "ts": "2026-06-15T09:00:00.000Z" });
        temp.write("game/.ai/agents.jsonl", &format!("{row}\n"));
    });
    assert!(killed.is_refusal(), "killed: {killed:?}");
    let silent = stop_beside(|temp, sub| {
        agent(temp, "aaaa1111", &format!("{sub}/a.rs"), None);
        let file = std::fs::File::options().write(true).open(temp.path("t/subagents/agent-aaaa1111.jsonl")).unwrap();
        file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 60 * 60)).unwrap();
    });
    assert!(silent.is_refusal(), "died without a word: {silent:?}");
    let elsewhere = stop_beside(|temp, _| agent(temp, "aaaa1111", &temp.path("game/b.rs"), None));
    assert!(elsewhere.is_refusal(), "works outside the submodule: {elsewhere:?}");
}

#[test]
fn a_moved_pin_holds_the_session_that_moved_it_once_until_it_is_committed() {
    let temp = TempDir::new("drift-pins");
    std::fs::create_dir_all(temp.path("home")).unwrap();
    let (game, sub) = world(&temp);
    touched(&temp, &game, &sub, "mover");

    let clean = stop(&temp, &game, "mover").run(CHECK).unwrap();
    assert!(!clean.is_refusal(), "{clean:?}");

    temp.write("game/rapid-game/a.rs", "fn a() { 2 }\n");
    git(&sub, &["commit", "-q", "-am", "work"]);
    let other = stop(&temp, &game, "bystander").assert_within(CHECK, Budget::ORDINARY).unwrap();
    assert!(!other.is_refusal(), "a session that did not move it: {other:?}");

    let held = stop(&temp, &game, "mover").run(CHECK).unwrap();
    assert!(held.is_refusal() && format!("{held:?}").contains("rapid-game"), "{held:?}");
    let call = stop(&temp, &game, "mover").build();
    let again = CHECK.run(&call).expect("a verdict");
    assert!(!again.is_refusal(), "held once per pin: {again:?}");
    assert_eq!(call.env.starts(), 0, "the recorded pin is known while the project's refs stay");

    git(&game, &["commit", "-q", "-am", "pin moved"]);
    touched(&temp, &game, &sub, "later");
    let committed = stop(&temp, &game, "later").run(CHECK).unwrap();
    assert!(!committed.is_refusal(), "{committed:?}");
}
