//! The service's own code behind a real port, in the process of the test.

// Each test file uses its own part of this module.
#![allow(dead_code)]

pub mod load;

use std::io;
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use hook_core::testing::TempDir;
use hook_core::{Answer, Call, Check, Event, Runner, Verdict};
use hook_service::event::Host;
use hook_service::hooks::ported;
use hook_service::http::{self, TOKEN_HEADER};
use hook_service::lease::Lease;
use hook_service::meter::{FileTickets, Meter};
use hook_service::pause::Pauses;
use hook_service::proof::{self, NONCE_HEADER};
use hook_service::server::Server;
use hook_service::times;
use kit_base::{Clock, Env};
use serde_json::{json, Value};

pub const WAIT: Duration = Duration::from_secs(20);
const TOKEN: &str = "a-token";

/// Stands for a hook with no port yet.
struct Passes(&'static str);

impl Check for Passes {
    fn name(&self) -> &'static str {
        self.0
    }

    fn check_id(&self) -> &'static str {
        self.0
    }

    fn run(&self, _call: &Call) -> Verdict {
        Ok(Answer::pass())
    }
}

/// `checks`, and one that passes for each hook of these events that is not among them.
pub fn with_stand_ins(mut checks: Vec<&'static dyn Check>, events: &[(Event, &str)]) -> Vec<&'static dyn Check> {
    for (event, tool) in events {
        for hook in Runner::new(checks.clone()).unported(*event, tool) {
            if !checks.iter().any(|check| check.name() == hook) {
                checks.push(Box::leak(Box::new(Passes(hook))));
            }
        }
    }
    checks
}

pub struct Service {
    pub dir: TempDir,
    pub server: Arc<Server>,
    port: u16,
}

impl Service {
    /// The ported hooks on Bash calls.
    pub fn start(file: FileTickets) -> Service {
        Service::with(with_stand_ins(ported(), &[(Event::PreToolUse, "Bash"), (Event::PostToolUse, "Bash")]), file)
    }

    pub fn with(checks: Vec<&'static dyn Check>, file: FileTickets) -> Service {
        let dir = TempDir::new("service");
        dir.write("registry.json", "{}\n");
        // A web server that runs, so that none is started.
        dir.write("home/claude-kit-web/server.json", &json!({ "pid": std::process::id(), "port": 1 }).to_string());
        let kit_root = kit_base::jspath::realpath(concat!(env!("CARGO_MANIFEST_DIR"), "/../../..")).expect("the kit's folder");
        let pauses = Pauses::on(&dir.path("pauses.jsonl"), Clock::system().now_ms);
        let host = Host {
            pauses,
            runner: Runner::new(checks),
            machine: Env::from_process(),
            kit_root,
            meter: Meter::filing_with(dir.path("times.jsonl"), file),
            ahead: Default::default(),
            later: Default::default(),
            modes: Default::default(),
        };
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = Server::new(host, TOKEN.into(), port);
        let accepting = Arc::clone(&server);
        thread::spawn(move || accepting.accept(listener));
        let service = Service { dir, server, port };
        service.repo("repo");
        service
    }

    /// Its lease, as a client reads it.
    pub fn lease(&self) -> Lease {
        Lease { pid: std::process::id(), port: self.port, token: TOKEN.into(), root: self.server.host.kit_root.clone() }
    }

    /// Makes a repo that uses the kit.
    pub fn repo(&self, name: &str) {
        self.dir.write(&format!("{name}/.ai/config.yml"), "ids:\n  key: \"KIT\"\n");
        self.dir.write(&format!("{name}/src/lib.rs"), "");
        assert!(kit_base::exec::git_try(&["init", "-q"], &self.dir.path(name), &Env::from_process()).ok);
    }

    /// Commits every file of a repo.
    pub fn commit(&self, name: &str) {
        let own = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
        for step in [&["add", "-A"][..], &["commit", "-q", "-m", "x"]] {
            let done = kit_base::exec::git_try(&[&own[..], step].concat(), &self.dir.path(name), &Env::from_process());
            assert!(done.ok, "{}", done.out);
        }
    }

    /// Prints what the ported hooks and the whole events cost so far.
    pub fn print_times(&self) {
        self.server.host.meter.times.flush();
        let table = times::printed(&self.dir.path("times.jsonl"));
        table.lines().filter(|line| ported().iter().any(|check| line.starts_with(check.name())) || line.starts_with('(')).for_each(|line| println!("{line}"));
    }

    /// Asks as Claude Code does: one connection for one event.
    pub fn send(&self, repo: &str, payload: &Value) -> io::Result<Value> {
        self.send_with(repo, payload, &[])
    }

    /// `send`, from a session with these variables set.
    pub fn send_with(&self, repo: &str, payload: &Value, set: &[(&str, &str)]) -> io::Result<Value> {
        let event = payload["hook_event_name"].as_str().unwrap();
        self.request("POST", &format!("/event/{event}"), &self.body(repo, payload, set))
    }

    /// The request body of an event.
    pub fn body(&self, repo: &str, payload: &Value, set: &[(&str, &str)]) -> String {
        let mut env = json!({
            "CLAUDE_KIT_TURN_STATE": self.dir.path("state"),
            "CLAUDE_KIT_REAP_STAMP_DIR": self.dir.path("reap"),
            "CLAUDE_KIT_BUILD_SLOT_DIR": self.dir.path("slots"),
            "CLAUDE_HOME": self.dir.path("home"),
            "CODEX_HOME": self.dir.path("codex"),
            "CLAUDE_KIT_REGISTRY": self.dir.path("registry.json"),
        });
        set.iter().for_each(|(name, value)| env[*name] = json!(value));
        json!({ "payload": payload, "env": env, "cwd": self.dir.path(repo) }).to_string()
    }

    pub fn health(&self) -> io::Result<Value> {
        self.request("GET", "/health", "")
    }

    fn request(&self, method: &str, path: &str, body: &str) -> io::Result<Value> {
        let nonce = proof::random()?;
        let (status, text) = http::send(self.port, method, path, &[(NONCE_HEADER, &nonce), (TOKEN_HEADER, TOKEN)], body, WAIT)?;
        assert_eq!(status, 200, "{text}");
        Ok(proof::open(TOKEN, &nonce, &text).expect("a proved answer"))
    }

    pub fn ask(&self, event: &str, agent: &str, command: &str) -> Value {
        let payload = json!({ "hook_event_name": event, "session_id": "s1", "agent_id": agent, "tool_name": "Bash", "tool_input": { "command": command } });
        self.send("repo", &payload).unwrap()
    }
}
