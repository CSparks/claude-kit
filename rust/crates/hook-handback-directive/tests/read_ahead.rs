//! Reading ahead changes no answer and no file: a prompt says the same after it, beside it and without it.

use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use hook_core::testing::{TempDir, TestCall};
use hook_handback_directive::{read_ahead, CHECK};
use hook_parity::kit_root;
use kit_base::Env;
use serde_json::json;

const SESSION: &str = "ahead";

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_millis() as i64
}

/// A repo whose ended worker never read its finished run, so the prompt searches its transcript and speaks.
struct Repo {
    dir: TempDir,
    now: i64,
}

impl Repo {
    fn new() -> Repo {
        let dir = TempDir::new("handback-ahead");
        let now = now();
        let at = |minutes: i64| kit_base::iso_time::iso_string(now - minutes * 60_000);
        dir.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        dir.write("repo/.ai/tickets/KIT-T1-x.md", "---\nid: KIT-T1\nstatus: doing\n---\n");
        let row = json!({ "ts": at(60), "firstSeen": at(90), "id": "abc123", "scope": "implementer", "status": "done", "task": "work", "tickets": ["KIT-T1"] });
        dir.write("repo/.ai/agents.jsonl", &format!("{row}\n"));
        dir.write("repo/target/broker/finished.log", &format!("{} j-1 failed agent=abc123 ticket=KIT-T1\n", at(30)));
        dir.write("home/projects/p/ahead/subagents/agent-abc123.jsonl", &format!("{}\n", json!({ "timestamp": at(1), "text": "nothing of the run" })));
        let made = kit_base::exec::git_try(&["init", "-q"], &dir.path("repo"), &Env::from_process());
        assert!(made.ok, "{}", made.out);
        let script = format!("{}/scripts/hydrate-db.mjs", kit_root());
        let ran = std::process::Command::new("node").args([script.as_str(), "--root", dir.path("repo").as_str(), "--db", dir.path("kit.sqlite").as_str()]).output().expect("node");
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        Repo { dir, now }
    }

    fn vars(&self) -> [(&'static str, String); 5] {
        let home = self.dir.path("home");
        [("CLAUDE_HOME", home.clone()), ("HOME", home.clone()), ("USERPROFILE", home), ("CLAUDE_KIT_DB", self.dir.path("kit.sqlite")), ("CLAUDE_KIT_TURN_STATE", self.dir.path("state"))]
    }

    fn prompt(&self) -> String {
        let event = json!({ "hook_event_name": "UserPromptSubmit", "session_id": SESSION, "prompt": "hello" });
        let call = TestCall::new(event).cwd(&self.dir.path("repo")).kit_root(&kit_root()).now_ms(self.now);
        let call = self.vars().iter().fold(call, |call, (name, value)| call.env(name, value));
        let answer = call.run(CHECK).expect("the check runs");
        format!("{answer:?}").replace(&self.dir.path(""), "<repo>/")
    }

    fn read_ahead(&self) {
        let vars = self.vars();
        let env = Env::from_pairs(vars.iter().map(|(name, value)| (*name, value.as_str())).collect::<Vec<_>>());
        read_ahead(&self.dir.path("repo"), SESSION, &env.for_event(), &kit_root(), self.now);
    }

    /// Every file of the repo's own, with its text.
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        let mut folders = vec![std::path::PathBuf::from(self.dir.path("repo/.ai")), std::path::PathBuf::from(self.dir.path("repo/target"))];
        let mut found = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                if entry.path().is_dir() {
                    folders.push(entry.path());
                } else {
                    found.push((entry.path().to_string_lossy().into_owned(), std::fs::read(entry.path()).unwrap_or_default()));
                }
            }
        }
        found.sort();
        found
    }
}

#[test]
fn a_prompt_tells_a_noted_unchecked_hand_back_once() {
    let repo = Repo::new();
    let turns = kit_store::turn_state::TurnStore { dir: repo.dir.path("state"), uid: None, dry_run: false };
    let env = Env::from_process().for_event();
    let root = kit_base::paths::git_root(&repo.dir.path("repo"), &env);
    kit_store::unchecked_handbacks::note(&turns, &root, SESSION, "a9", &["crates/x".to_string()], "queued", &[]);
    assert!(repo.prompt().contains("UNCHECKED: agent a9 handed back crates/x"));
    assert!(!repo.prompt().contains("UNCHECKED"));
}

#[test]
fn a_prompt_answers_the_same_after_and_beside_a_reading_ahead() {
    let cold = Repo::new().prompt();
    assert!(cold.contains("left work open") && cold.contains("j-1"), "the case meant to speak does: {cold}");

    let warmed = Repo::new();
    let before = warmed.files();
    warmed.read_ahead();
    assert_eq!(warmed.files(), before, "reading ahead writes nothing of the repo");
    assert_eq!(warmed.prompt(), cold);

    for _ in 0..3 {
        let beside = Repo::new();
        let answer = thread::scope(|scope| {
            scope.spawn(|| beside.read_ahead());
            beside.prompt()
        });
        assert_eq!(answer, cold);
    }
}

#[test]
fn a_transcript_that_grew_after_the_reading_ahead_is_read_again() {
    let repo = Repo::new();
    repo.read_ahead();
    let read = json!({ "timestamp": kit_base::iso_time::iso_string(repo.now), "text": "the run j-1 passed" });
    repo.dir.write("home/projects/p/ahead/subagents/agent-abc123.jsonl", &format!("{read}\n{read}\n"));
    assert!(!repo.prompt().contains("j-1"), "the run was read, so it is not listed");
}
