//! Reading ahead changes no answer and no turn state: a prompt says the same after it, beside it and without it.

use std::thread;

use hook_core::testing::{TempDir, TestCall};
use hook_landed_notice::pending::{pending, Pending};
use hook_landed_notice::{read_ahead, warm, CHECK};
use kit_base::Env;
use serde_json::json;

fn git(dir: &str, args: &[&str]) {
    let mut all = vec!["-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    all.extend_from_slice(args);
    let done = std::process::Command::new("git").args(all).output().unwrap();
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

/// A session whose ended agent left a framework file uncommitted, so the prompt reads its transcripts and speaks.
struct Session(TempDir);

impl Session {
    fn new() -> Session {
        let temp = TempDir::new("landed-ahead");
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
        Session(temp)
    }

    fn prompt(&self) -> String {
        let temp = &self.0;
        let payload = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "live", "prompt": "go on", "cwd": temp.path("game"), "transcript_path": temp.path("t.jsonl") });
        let system = |name: &str| std::env::var(name).unwrap_or_default();
        let answer = TestCall::new(payload)
            .cwd(&temp.path("game"))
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
        let name = std::path::PathBuf::from(temp.path("")).file_name().expect("the folder").to_string_lossy().into_owned();
        format!("{answer:?}").replace(&name, "<temp>")
    }

    fn read_ahead(&self) {
        read_ahead(&self.0.path("t.jsonl"));
    }

    fn has_state(&self) -> bool {
        std::path::Path::new(&self.0.path("state")).exists()
    }
}

/// What the next prompt finds pending, and the programs it starts for that.
fn found(repo: &str) -> (Vec<Pending>, u32) {
    let env = Env::from_process().for_event();
    let found = pending(repo, 0, &env, &mut json!({}), &|shas| shas);
    (found, env.starts() + env.shared_starts())
}

#[test]
fn a_warmed_repo_answers_the_same_and_starts_no_git_until_a_ref_moves_again() {
    let temp = TempDir::new("landed-warm");
    temp.write("repo/a.txt", "1");
    let repo = temp.path("repo");
    for args in [&["init", "-q", "-b", "main"][..], &["add", "."], &["commit", "-q", "-m", "seed"], &["remote", "add", "origin", "nowhere"]] {
        git(&repo, args);
    }
    git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let commit = |subject: &str| git(&repo, &["commit", "-q", "--allow-empty", "-m", subject]);

    commit("first");
    let (cold, starts) = found(&repo);
    assert!(cold.len() == 1 && starts > 0, "{cold:?}, {starts} starts");

    commit("second");
    warm(&repo, &Env::from_process().for_event());
    let (warmed, starts) = found(&repo);
    assert_eq!(starts, 0);
    assert_eq!(warmed.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["second", "first"]);

    git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD~1"]);
    warm(&repo, &Env::from_process().for_event());
    let (moved, starts) = found(&repo);
    assert_eq!((moved.len(), starts), (1, 0));
}

#[test]
fn a_prompt_answers_the_same_after_and_beside_a_reading_ahead() {
    let cold = Session::new().prompt();
    assert!(cold.contains("agent aaaa1111") && cold.contains("src/a.rs"), "the case meant to speak does: {cold}");

    let warmed = Session::new();
    warmed.read_ahead();
    assert!(!warmed.has_state(), "nothing is marked as said");
    assert_eq!(warmed.prompt(), cold);

    for _ in 0..3 {
        let beside = Session::new();
        let answer = thread::scope(|scope| {
            scope.spawn(|| beside.read_ahead());
            beside.prompt()
        });
        assert_eq!(answer, cold);
    }
}
