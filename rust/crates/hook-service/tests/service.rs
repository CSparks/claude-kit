//! The built service as a process of its own, asked over its port.

use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use hook_core::testing::TempDir;
use hook_service::http::{self, TOKEN_HEADER};
use hook_service::lease::{Lease, Place};
use hook_service::proof::{self, NONCE_HEADER};
use hook_service::server::MOST_UNPROVED;
use kit_base::Env;
use serde_json::{json, Value};

const PROGRAM: &str = env!("CARGO_BIN_EXE_hook-service");
const WAIT: Duration = Duration::from_secs(20);
const REFUSED: u16 = 403;

fn kit_root() -> String {
    kit_base::jspath::realpath(concat!(env!("CARGO_MANIFEST_DIR"), "/../../..")).expect("the kit's folder")
}

/// One machine: its lease folder, a home and a repo. Every service started on it is ended with it.
struct Machine {
    dir: TempDir,
    children: Vec<Child>,
    settings: Vec<(&'static str, String)>,
}

impl Machine {
    fn new() -> Machine {
        let dir = TempDir::new("service");
        dir.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        dir.write("registry.json", "{}\n");
        Machine { dir, children: Vec::new(), settings: vec![("KIT_HOOKS_CHECK_MS", "100".into()), ("KIT_HOOKS_CLAUDE_CHECK", "none".into())] }
    }

    fn with(mut self, name: &'static str, value: &str) -> Machine {
        self.settings.push((name, value.to_string()));
        self
    }

    fn env(&self) -> Env {
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_HOOK_SERVICE_DIR", &self.dir.path("lease"));
        env.set("CLAUDE_KIT_REGISTRY", &self.dir.path("registry.json"));
        env.set("CLAUDE_KIT_DB", &self.dir.path("db/kit.sqlite"));
        for (name, value) in &self.settings {
            env.set(name, value);
        }
        env
    }

    fn place(&self) -> Place {
        Place::of(&self.env())
    }

    fn command(&self, root: &str) -> Command {
        let mut command = Command::new(PROGRAM);
        command.args(["--root", root]).env_clear().envs(self.env().iter()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    }

    fn start(&mut self, root: &str) -> Lease {
        let child = self.command(root).spawn().expect("the service starts");
        self.children.push(child);
        self.wait_for(|place| place.live())
    }

    fn wait_for<T>(&self, look: impl Fn(&Place) -> Option<T>) -> T {
        let (place, started) = (self.place(), Instant::now());
        loop {
            if let Some(found) = look(&place) {
                return found;
            }
            assert!(started.elapsed() < WAIT, "nothing in time");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// The environment one session sends, its state folders its own.
    fn session(&self, name: &str) -> Value {
        json!({
            "CLAUDE_KIT_TURN_STATE": self.dir.path(&format!("{name}/state")),
            "CLAUDE_KIT_REAP_STAMP_DIR": self.dir.path(&format!("{name}/reap")),
            "CLAUDE_HOME": self.dir.path(&format!("{name}/home")),
            "CLAUDE_KIT_REGISTRY": self.dir.path("registry.json"),
        })
    }

    fn body(&self, session: &str, script: &str) -> String {
        let payload = json!({ "hook_event_name": "PreToolUse", "session_id": session, "tool_name": "Workflow", "tool_input": { "script": script } });
        json!({ "payload": payload, "env": self.session(session), "cwd": self.dir.path("repo") }).to_string()
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        for child in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(lease) = self.place().read() {
            let _ = fs::write(self.dir.path("lease/off"), "");
            let started = Instant::now();
            while TcpStream::connect(("127.0.0.1", lease.port)).is_ok() && started.elapsed() < WAIT {
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

fn ask(lease: &Lease, event: &str, body: &str) -> io::Result<(u16, Value)> {
    let nonce = proof::random()?;
    let headers = [(NONCE_HEADER, nonce.as_str()), (TOKEN_HEADER, lease.token.as_str())];
    let (status, text) = http::send(lease.port, "POST", &format!("/event/{event}"), &headers, body, WAIT)?;
    let answer = proof::open(&lease.token, &nonce, &text);
    assert_eq!(answer.is_none(), status == REFUSED, "every answer but a refusal is proved");
    Ok((status, answer.unwrap_or_default()))
}

const UNLABELLED: &str = "await agent('look', { effort: 1 });";

#[test]
fn a_gate_answers_and_only_the_holder_of_the_token_may_ask() {
    let mut machine = Machine::new();
    let lease = machine.start(&kit_root());
    let body = machine.body("s1", UNLABELLED);
    let (status, answer) = ask(&lease, "PreToolUse", &body).unwrap();
    assert_eq!((status, &answer["status"]), (200, &json!(2)));
    assert!(answer["stderr"].as_str().unwrap().contains("BLOCKED"), "{answer}");
    let (_, passed) = ask(&lease, "PreToolUse", &machine.body("s1", "return 1;")).unwrap();
    assert_eq!(passed["status"], 0);

    let stranger = Lease { token: "0".repeat(lease.token.len()), ..lease.clone() };
    assert_eq!(ask(&stranger, "PreToolUse", &body).unwrap().0, 403);
    assert_eq!(ask(&Lease { token: String::new(), ..lease.clone() }, "PreToolUse", &body).unwrap().0, 403);
}

#[test]
fn it_fills_the_work_item_database_when_it_starts() {
    let mut machine = Machine::new();
    machine.start(&kit_root());
    machine.wait_for(|_| fs::exists(machine.dir.path("db/kit.sqlite")).unwrap().then_some(()));
}

#[test]
fn a_program_that_took_the_port_of_a_dead_service_gets_no_token_and_is_not_believed() {
    let machine = Machine::new();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let lease = Lease { pid: 1, port: listener.local_addr().unwrap().port(), token: proof::random().unwrap(), root: kit_root() };
    machine.place().create().unwrap();
    machine.place().write(&lease).unwrap();
    let other = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut seen = [0; 4096];
        let count = stream.read(&mut seen).unwrap();
        stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 9\r\n\r\n{\"pid\":1}").unwrap();
        String::from_utf8_lossy(&seen[..count]).into_owned()
    });
    assert_eq!(machine.place().live(), None);
    let seen = other.join().unwrap();
    assert!(seen.starts_with("GET /health") && !seen.contains(&lease.token), "{seen}");
    fs::remove_file(machine.dir.path("lease/service.json")).unwrap();
}

#[test]
fn a_request_is_refused_on_its_head_and_idle_connections_are_capped() {
    let mut machine = Machine::new();
    let lease = machine.start(&kit_root());
    let mut stream = TcpStream::connect(("127.0.0.1", lease.port)).unwrap();
    let started = Instant::now();
    write!(stream, "POST /event/PreToolUse HTTP/1.1\r\nhost: 127.0.0.1:{}\r\n{TOKEN_HEADER}: no\r\ncontent-length: 1000\r\n\r\n", lease.port).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    assert!(started.elapsed() < Duration::from_secs(5), "it did not wait for the body");

    let idle: Vec<_> = (0..MOST_UNPROVED).map(|_| TcpStream::connect(("127.0.0.1", lease.port)).unwrap()).collect();
    assert!(machine.wait_for(|place| Some(place.live().is_none())), "one more is turned away");
    drop(idle);
    assert_eq!(machine.wait_for(|place| place.live()), lease);
}

#[test]
fn input_that_cannot_be_read_is_refused_at_a_gate_and_named_elsewhere() {
    let mut machine = Machine::new();
    let lease = machine.start(&kit_root());
    let no_folder = json!({ "payload": { "hook_event_name": "PreToolUse", "tool_name": "Workflow" } }).to_string();
    let other_event = json!({ "payload": { "hook_event_name": "Stop" }, "cwd": machine.dir.path("repo") }).to_string();
    for body in ["", "<html>", "[]", "{}", no_folder.as_str(), other_event.as_str()] {
        let (status, answer) = ask(&lease, "PreToolUse", body).unwrap();
        assert_eq!((status, &answer["status"]), (200, &json!(2)), "{body}");
        assert!(answer["stderr"].as_str().unwrap().contains("(check-id hook-input)"));
    }
    let (_, answer) = ask(&lease, "SubagentStart", "<html>").unwrap();
    assert_eq!(answer["status"], 0);
    assert!(answer["stderr"].as_str().unwrap().contains("none of its hooks ran"));
}

#[test]
fn an_event_with_unported_hooks_is_handed_back() {
    let mut machine = Machine::new();
    let lease = machine.start(&kit_root());
    let payload = json!({ "hook_event_name": "PreCompact", "session_id": "s1" });
    let body = json!({ "payload": payload, "env": {}, "cwd": machine.dir.path("repo") }).to_string();
    let (status, answer) = ask(&lease, "PreCompact", &body).unwrap();
    assert_eq!((status, answer), (409, json!({ "unported": ["flush"] })));
    assert_eq!(ask(&lease, "Setup", &body).unwrap().0, 404);
}

#[test]
fn two_sessions_at_once_keep_their_own_records() {
    let mut machine = Machine::new();
    let lease = machine.start(&kit_root());
    thread::scope(|scope| {
        for session in ["left", "right"] {
            let (machine, lease) = (&machine, &lease);
            scope.spawn(move || {
                for _ in 0..5 {
                    assert_eq!(ask(lease, "PreToolUse", &machine.body(session, UNLABELLED)).unwrap().1["status"], 2);
                }
            });
        }
    });
    let table = machine.wait_for(|_| {
        let printed = machine.command(&kit_root()).arg("--times").stdout(Stdio::piped()).output().unwrap();
        Some(String::from_utf8(printed.stdout).unwrap()).filter(|table| table.starts_with("10 events"))
    });
    let gate: Vec<&str> = table.lines().find(|line| line.starts_with("workflow-gate")).unwrap().split_whitespace().collect();
    assert_eq!((gate[1], gate[4], gate[8]), ("10", "100.0%", "0"), "runs, share that acted, programs: {table}");
    for session in ["left", "right"] {
        let records = fs::read_to_string(machine.dir.path(&format!("{session}/reap/gate-strictness.jsonl"))).unwrap();
        assert_eq!(records.lines().count(), 5);
        assert!(records.lines().all(|line| line.contains(&format!("\"session\":\"{session}\""))), "{records}");
        assert!(fs::exists(machine.dir.path(&format!("{session}/state/gate-heartbeats/{session}/run.PreToolUse.workflow-gate.mjs"))).unwrap());
    }
}

#[test]
fn a_killed_service_leaves_a_lease_nobody_answers_and_a_new_one_takes_over() {
    let mut machine = Machine::new();
    let first = machine.start(&kit_root());
    machine.children[0].kill().unwrap();
    machine.children[0].wait().unwrap();
    assert!(ask(&first, "PreToolUse", &machine.body("s1", UNLABELLED)).is_err(), "the client sees an error, never a pass");
    assert_eq!(machine.place().live(), None);
    let second = machine.start(&kit_root());
    assert!(second.pid != first.pid && second.token != first.token);
    assert_eq!(ask(&second, "PreToolUse", &machine.body("s1", UNLABELLED)).unwrap().1["status"], 2);
}

#[test]
fn the_start_command_starts_one_and_returns_while_it_runs() {
    let machine = Machine::new();
    let start = || {
        let mut command = machine.command(&kit_root());
        // Read to its end, as a caller with pipes does: a service holding them would hang this.
        command.arg("--start").stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap()
    };
    let both = thread::scope(|scope| [scope.spawn(start), scope.spawn(start)].map(|one| one.join().unwrap()));
    assert!(both.iter().all(|done| done.status.success()), "{both:?}");
    let lease = machine.place().live().expect("it runs on");
    assert!(start().status.success());
    assert_eq!(machine.place().live(), Some(lease));
}

#[test]
fn a_newer_published_kit_takes_over() {
    let mut machine = Machine::new();
    let at = |name: &str| machine.dir.path(&format!("runtime/{name}"));
    let program = if cfg!(windows) { "hook-service.exe" } else { "hook-service" };
    for kit in ["aaa1111", "bbb2222"] {
        fs::create_dir_all(format!("{}/bin", at(kit))).unwrap();
        fs::copy(PROGRAM, format!("{}/bin/{program}", at(kit))).unwrap();
    }
    let (old, new, current) = (at("aaa1111"), at("bbb2222"), at("current"));
    let mut command = Command::new(format!("{old}/bin/{program}"));
    command.args(["--root", &old]).env_clear().envs(machine.env().iter()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    machine.children.push(command.spawn().unwrap());
    let first = machine.wait_for(|place| place.live());
    link(&new, &current);
    let second = machine.wait_for(|place| place.live().filter(|lease| lease.pid != first.pid));
    assert!(second.root.ends_with("bbb2222"), "{second:?}");
    assert!(machine.children[0].wait().unwrap().success(), "the old one ends");
}

#[cfg(windows)]
fn link(target: &str, link: &str) {
    let quoted = |path: &str| path.replace('/', "\\");
    let done = Command::new("cmd").args(["/c", "mklink", "/J", &quoted(link), &quoted(target)]).stdout(Stdio::null()).status().unwrap();
    assert!(done.success());
}

#[cfg(unix)]
fn link(target: &str, link: &str) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn it_ends_when_no_session_is_left_and_when_switched_off() {
    let mut quiet = Machine::new().with("KIT_HOOKS_IDLE_MS", "200").with("KIT_HOOKS_GONE_MS", "200");
    quiet.start(&kit_root());
    assert!(quiet.children[0].wait().unwrap().success());
    assert_eq!(quiet.place().read(), None, "it takes its lease along");

    let mut switched = Machine::new();
    switched.start(&kit_root());
    switched.dir.write("lease/off", "");
    assert!(switched.children[0].wait().unwrap().success());
    assert!(!switched.command(&kit_root()).arg("--start").status().unwrap().success(), "it stays off");
}
