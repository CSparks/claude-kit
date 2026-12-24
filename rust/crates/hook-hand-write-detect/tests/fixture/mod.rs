//! A throwaway adopted repo with its own turn state, home and Codex folder, and a shell call run as Pre, action, Post.

#![allow(dead_code)]

use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_core::Answer;
use hook_hand_write_detect::CHECK;
use kit_base::{paths, Clock, Env};
use kit_store::frameworks::hand_writes::hand_writes;
use kit_store::tool_writes::{hash_of, record_predicted_write, record_tool_write};
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

pub const SESSION: &str = "S1";
const SETTLE_MS: &str = "600";
const INHERITED: &[&str] = &["PATH", "PATHEXT", "SystemRoot", "SystemDrive", "windir", "ComSpec"];

pub struct Repo {
    scratch: TempDir,
    pub dir: String,
    /// The root as git names it, which keys the turn state.
    pub root: String,
    env: Env,
    next: std::cell::Cell<u32>,
}

pub fn now_ms() -> i64 {
    Clock::system().now_ms
}

impl Repo {
    /// Two committed source files and a `.ai` folder.
    pub fn new(label: &str) -> Repo {
        let repo = Repo::bare(label);
        std::fs::create_dir_all(repo.path(".ai")).expect("fixture");
        repo
    }

    /// The same without `.ai`.
    pub fn bare(label: &str) -> Repo {
        let scratch = TempDir::new(label);
        let dir = scratch.path("repo");
        let machine = Env::from_process();
        let mut env = Env::default();
        for name in INHERITED {
            if let Some(value) = machine.get(name) {
                env.set(name, value);
            }
        }
        for (name, place) in [("HOME", "home"), ("USERPROFILE", "home"), ("TEMP", "tmp"), ("TMP", "tmp"), ("TMPDIR", "tmp")] {
            std::fs::create_dir_all(scratch.path(place)).expect("fixture");
            env.set(name, &scratch.path(place));
        }
        env.set("GIT_CONFIG_NOSYSTEM", "1");
        env.set("CLAUDE_KIT_TURN_STATE", &scratch.path("state"));
        env.set("CODEX_HOME", &scratch.path("codex"));
        env.set("CLAUDE_KIT_WRITE_SETTLE_MS", SETTLE_MS);
        std::fs::create_dir_all(&dir).expect("fixture");
        let mut repo = Repo { scratch, dir, root: String::new(), env, next: Default::default() };
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [("user.email", "t@example.com"), ("user.name", "t"), ("core.autocrlf", "false"), ("commit.gpgsign", "false")] {
            repo.git(&["config", key, value]);
        }
        repo.write("src/a.mjs", "export const a = 1;\n");
        repo.write("src/b.mjs", "export const b = 2;\n");
        repo.commit("seed");
        repo.root = paths::git_root(&repo.dir, &repo.env);
        repo
    }

    pub fn path(&self, rel: &str) -> String {
        format!("{}/{rel}", self.dir)
    }

    pub fn scratch(&self, rel: &str) -> String {
        self.scratch.path(rel)
    }

    pub fn write(&self, rel: &str, text: &str) {
        self.scratch.write(&format!("repo/{rel}"), text);
    }

    pub fn git(&self, args: &[&str]) {
        let done = Command::new("git").args(args).current_dir(&self.dir).env_clear().envs(self.env.iter()).output().expect("git");
        assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    }

    pub fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    pub fn turns(&self) -> TurnStore {
        TurnStore { dir: self.scratch("state"), uid: None, dry_run: false }
    }

    /// The paths the session's ledger holds.
    pub fn flagged(&self, session: &str) -> Vec<String> {
        let mut held = hand_writes(&self.turns(), &self.root, session);
        held.sort();
        held
    }

    pub fn call(&self, payload: Value, extra: &[(&str, &str)]) -> Answer {
        let mut call = TestCall::new(payload).cwd(&self.dir).now_ms(now_ms());
        for (name, value) in self.env.iter() {
            call = call.env(name, value);
        }
        for (name, value) in extra {
            call = call.env(name, value);
        }
        call.run(CHECK).expect("the check ran")
    }

    pub fn id(&self) -> String {
        self.next.set(self.next.get() + 1);
        format!("t{}", self.next.get())
    }

    /// Pre, `action`, Post of one Bash call of `session`.
    pub fn run(&self, session: &str, command: &str, action: impl FnOnce()) -> Answer {
        self.run_in("Bash", session, command, action)
    }

    pub fn run_in(&self, tool: &str, session: &str, command: &str, action: impl FnOnce()) -> Answer {
        let id = self.id();
        let pre = self.call(payload("PreToolUse", tool, session, "", &id, command), &[]);
        assert_eq!(pre.refusal, None, "the snapshot refused");
        action();
        self.call(payload("PostToolUse", tool, session, "", &id, command), &[])
    }

    /// The recorder's prediction for a Write of `text`, made now.
    pub fn predict(&self, writer: &str, rel: &str, text: &str) {
        record_predicted_write(&self.turns(), &self.root, rel, self.path(rel).as_ref(), &json!({ "content": text }), writer, now_ms(), &self.env);
    }

    /// The recorder's confirmation that `writer` left `text` in `rel`, `age_ms` ago.
    pub fn confirm(&self, writer: &str, rel: &str, text: &str, age_ms: i64) {
        record_tool_write(&self.turns(), &self.root, rel, &hash_of(text.as_bytes()), now_ms() - age_ms, writer, false);
    }

    /// An Edit or Write by `writer`: predicted, saved and confirmed.
    pub fn edit(&self, writer: &str, rel: &str, text: &str) {
        self.predict(writer, rel, text);
        self.write(rel, text);
        self.confirm(writer, rel, text, 0);
    }
}

pub fn payload(event: &str, tool: &str, session: &str, agent: &str, id: &str, command: &str) -> Value {
    let mut payload = json!({ "hook_event_name": event, "tool_name": tool, "session_id": session, "tool_use_id": id, "tool_input": { "command": command } });
    if !agent.is_empty() {
        payload["agent_id"] = agent.into();
    }
    if event != "PreToolUse" {
        payload["tool_response"] = json!({});
    }
    payload
}

/// The refusal text names `file`.
pub fn blames(answer: &Answer, file: &str) -> bool {
    answer.refusal.as_deref().is_some_and(|text| text.contains("HAND WRITE") && text.contains(&format!("  {file}\n")))
}
