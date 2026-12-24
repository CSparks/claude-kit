//! The service's own code, asked over its port: a loop leads to one ticket and one order, and what an event costs.

use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use hook_core::testing::TempDir;
use hook_core::{Answer, Call, Check, Event, Runner, Verdict};
use hook_service::event::Host;
use hook_service::hooks::ported;
use hook_service::http::{self, TOKEN_HEADER};
use hook_service::meter::{FileTickets, Meter};
use hook_service::proof::{self, NONCE_HEADER};
use hook_service::server::Server;
use hook_service::times;
use kit_base::Env;
use serde_json::{json, Value};

const WAIT: Duration = Duration::from_secs(20);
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

/// The ported hooks, and one that passes for each hook of these events that has no port.
fn with_stand_ins(events: &[(Event, &str)]) -> Vec<&'static dyn Check> {
    let mut checks = ported();
    for (event, tool) in events {
        for hook in Runner::new(checks.clone()).unported(*event, tool) {
            if !checks.iter().any(|check| check.name() == hook) {
                checks.push(Box::leak(Box::new(Passes(hook))));
            }
        }
    }
    checks
}

struct Service {
    dir: TempDir,
    server: Arc<Server>,
    port: u16,
}

impl Service {
    fn start(file: FileTickets) -> Service {
        let dir = TempDir::new("cost");
        dir.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        dir.write("repo/src/lib.rs", "");
        dir.write("registry.json", "{}\n");
        assert!(kit_base::exec::git_try(&["init", "-q"], &dir.path("repo"), &Env::from_process()).ok);
        let kit_root = kit_base::jspath::realpath(concat!(env!("CARGO_MANIFEST_DIR"), "/../../..")).expect("the kit's folder");
        let runner = Runner::new(with_stand_ins(&[(Event::PreToolUse, "Bash"), (Event::PostToolUse, "Bash")]));
        let host = Host { runner, machine: Env::from_process(), kit_root, meter: Meter::filing_with(dir.path("times.jsonl"), file) };
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = Server::new(host, TOKEN.into(), port);
        let accepting = Arc::clone(&server);
        thread::spawn(move || accepting.accept(listener));
        Service { dir, server, port }
    }

    fn ask(&self, event: &str, agent: &str, command: &str) -> Value {
        let payload = json!({ "hook_event_name": event, "session_id": "s1", "agent_id": agent, "tool_name": "Bash", "tool_input": { "command": command } });
        let env = json!({
            "CLAUDE_KIT_TURN_STATE": self.dir.path("state"),
            "CLAUDE_KIT_REAP_STAMP_DIR": self.dir.path("reap"),
            "CLAUDE_KIT_BUILD_SLOT_DIR": self.dir.path("slots"),
            "CLAUDE_HOME": self.dir.path("home"),
            "CLAUDE_KIT_REGISTRY": self.dir.path("registry.json"),
        });
        let body = json!({ "payload": payload, "env": env, "cwd": self.dir.path("repo") }).to_string();
        let nonce = proof::random().unwrap();
        let (status, text) = http::send(self.port, "POST", &format!("/event/{event}"), &[(NONCE_HEADER, &nonce), (TOKEN_HEADER, TOKEN)], &body, WAIT).unwrap();
        assert_eq!(status, 200, "{text}");
        proof::open(TOKEN, &nonce, &text).expect("a proved answer")
    }
}

#[test]
fn a_looping_subagent_leads_to_one_ticket_and_one_order_to_the_main_thread() {
    static FILED: AtomicUsize = AtomicUsize::new(0);
    static STARTS: AtomicUsize = AtomicUsize::new(0);
    let service = Service::start(|_, tickets| {
        STARTS.fetch_add(1, Ordering::SeqCst);
        FILED.fetch_add(tickets.len(), Ordering::SeqCst);
        tickets.iter().map(|_| "KIT-T900".to_string()).collect()
    });
    for _ in 0..25 {
        let answer = service.ask("PreToolUse", "a1", "cargo check");
        assert_eq!((&answer["status"], answer["stdout"].as_str()), (&json!(0), Some("")), "a loop is never stopped, nor its subagent told");
    }
    let started = Instant::now();
    let told = loop {
        let answer = service.ask("PostToolUse", "", &format!("ls {:?}", started.elapsed()));
        if answer["stdout"] != "" {
            break answer;
        }
        assert!(started.elapsed() < WAIT, "nothing was told");
    };
    let document: Value = serde_json::from_str(told["stdout"].as_str().unwrap()).unwrap();
    let context = document["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert!(context.contains("Filed as KIT-T900. Dispatch a review agent") && context.contains("session s1, a1, Bash"), "{context}");
    assert_eq!(service.ask("PostToolUse", "", "ls again")["stdout"], "", "once");
    assert_eq!((FILED.load(Ordering::SeqCst), STARTS.load(Ordering::SeqCst)), (1, 1));
}

/// Prints the ported hooks and the whole event; a hook with no port is a stand-in, whose time is the core's alone. The
/// numbers of a loaded machine are no result.
#[test]
#[ignore = "a measurement: run alone, by name, with --release"]
fn what_a_bash_call_costs() {
    let service = Service::start(|_, tickets| tickets.iter().map(|_| String::new()).collect());
    let mut waited = [Vec::new(), Vec::new()];
    for i in 0..50 {
        for (event, waited) in ["PreToolUse", "PostToolUse"].into_iter().zip(&mut waited) {
            let started = Instant::now();
            let answer = service.ask(event, "", &format!("cd src && cargo check -p crate-{i} 2>&1 | tail -5"));
            waited.push(started.elapsed().as_secs_f64() * 1e3);
            assert_eq!(answer["status"], 0, "{answer}");
        }
    }
    for (event, mut waited) in ["PreToolUse", "PostToolUse"].into_iter().zip(waited) {
        waited.sort_by(f64::total_cmp);
        println!("{event} Bash, request to answer: median {:.2} ms, p90 {:.2} ms, max {:.2} ms", waited[24], waited[44], waited[49]);
    }
    service.server.host.meter.times.flush();
    let table = times::printed(&service.dir.path("times.jsonl"));
    let real = |line: &&str| ported().iter().any(|check| line.starts_with(check.name())) || line.starts_with(['h', '(']) && !line.starts_with("hand-");
    table.lines().filter(real).for_each(|line| println!("{line}"));
    let refused = service.ask("PreToolUse", "", "cd src && grep -rn needle .");
    assert_eq!(refused["status"], 2, "the gates judged here: {refused}");
}
