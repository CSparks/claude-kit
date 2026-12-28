//! A throwaway repo with the kit's state folders, for the tests of the hooks that ask this crate. A command is only text:
//! the test's own closure changes the files.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Call, Check};
use kit_base::exec::git_try;
use kit_base::{Clock, Env};
use kit_store::tool_writes::{hash_of, record_tool_write};
use serde_json::json;

pub struct Repo {
    pub dir: TempDir,
    pub env: Env,
    /// The kit whose `bin/` holds the verbs a command may name; "" for none.
    pub kit_root: String,
}

/// A shell call between its start and its end.
pub struct Started<'a> {
    repo: &'a Repo,
    session: String,
    id: String,
    command: String,
}

impl Repo {
    /// An adopted repo whose files `src/a.mjs`, `src/b.mjs`, `legacy/old.mjs` and one ticket are committed.
    pub fn new() -> Repo {
        let repo = Repo::bare();
        for (file, text) in [
            (".ai/config.yml", "legacy_dir: legacy\n"),
            (".ai/tickets/T-1.md", "one\n"),
            (".gitignore", "target/\n"),
            ("src/a.mjs", "export const a = 1;\n"),
            ("src/b.mjs", "export const b = 2;\n"),
            ("legacy/old.mjs", "export const o = 1;\n"),
        ] {
            repo.write(file, text);
        }
        repo.commit();
        repo
    }

    /// A repo without files and without `.ai`.
    pub fn bare() -> Repo {
        let dir = TempDir::new("tree-changes");
        let mut env = Env::from_process();
        for (name, below) in [
            ("CLAUDE_KIT_TURN_STATE", "state"),
            ("CLAUDE_KIT_HOLDERS_DIR", "holders"),
            ("CLAUDE_KIT_REGISTRY", "claude-kit-projects.json"),
            ("CODEX_HOME", "codex"),
            ("CLAUDE_HOME", "claude"),
            ("CLAUDE_CONFIG_DIR", "claude"),
        ] {
            env.set(name, &dir.path(below));
        }
        std::fs::create_dir_all(dir.path("repo")).expect("the temp folder is writable");
        let repo = Repo { dir, env, kit_root: String::new() };
        repo.git(&["init", "-q"]);
        repo
    }

    /// The repo's root as the hooks name it.
    pub fn root(&self) -> String {
        kit_base::paths::git_root(&self.dir.path("repo"), &self.env)
    }

    pub fn write(&self, below: &str, text: &str) {
        self.dir.write(&format!("repo/{below}"), text);
    }

    pub fn remove(&self, below: &str) {
        std::fs::remove_file(self.dir.path(&format!("repo/{below}"))).expect("the file is there");
    }

    pub fn git(&self, args: &[&str]) {
        let own = [&["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"], args].concat();
        let done = git_try(&own, &self.dir.path("repo"), &self.env);
        assert!(done.ok, "git {args:?}: {}", done.out);
    }

    pub fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "x"]);
    }

    /// What the recorder of another session's Edit or Write leaves for a file as it stands.
    pub fn record_edit(&self, rel: &str) {
        let bytes = std::fs::read(Path::new(&self.dir.path("repo")).join(rel)).expect("the file is there");
        let call = self.event("PostToolUse", "OTHER", "edit", "");
        record_tool_write(&crate::turns_of(&call), &self.root(), rel, &hash_of(&bytes), call.clock.now_ms, "OTHER|", false);
    }

    pub fn event(&self, name: &str, session: &str, id: &str, command: &str) -> Call {
        let payload = json!({
            "hook_event_name": name, "session_id": session, "tool_use_id": id, "tool_name": "Bash",
            "tool_input": { "command": command }, "tool_response": {},
        });
        let mut call = TestCall::new(payload).cwd(&self.dir.path("repo")).kit_root(&self.kit_root).now_ms(Clock::system().now_ms).build();
        call.env = self.env.for_event();
        call
    }

    pub fn start(&self, check: &dyn Check, session: &str, command: &str) -> Started<'_> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let id = format!("{session}-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        let started = Started { repo: self, session: session.to_string(), id, command: command.to_string() };
        let call = started.event("PreToolUse");
        assert_eq!(check.run(&call).expect("the check runs"), Answer::pass(), "nothing is said before a call");
        assert_eq!(call.env.starts() + call.env.shared_starts(), 0, "no program starts before a call");
        started
    }

    /// The answer after a call that ran `action`, and the programs started for it.
    pub fn call(&self, check: &dyn Check, command: &str, action: impl FnOnce()) -> (Answer, u32) {
        let started = self.start(check, "S1", command);
        action();
        started.end(check)
    }
}

impl Default for Repo {
    fn default() -> Repo {
        Repo::new()
    }
}

impl Started<'_> {
    pub fn event(&self, name: &str) -> Call {
        self.repo.event(name, &self.session, &self.id, &self.command)
    }

    pub fn end(&self, check: &dyn Check) -> (Answer, u32) {
        let call = self.event("PostToolUse");
        let answer = check.run(&call).expect("the check runs");
        (answer, call.env.starts() + call.env.shared_starts())
    }
}
