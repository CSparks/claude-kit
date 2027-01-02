//! Claude Code's hook lines, each run as Claude Code runs one: the program itself, no shell, the payload on standard input. Two
//! services at most at a time, all ended with the test. The shell commands are text: nothing runs one.

mod machine;

use std::fs;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Instant;

use hook_core::Event;
use hook_service::claude::parts_of;
use machine::{Machine, PROGRAM};
use serde_json::{json, Value};

const CLIENT: &str = env!("CARGO_BIN_EXE_kit-hook");
const EXE: &str = std::env::consts::EXE_SUFFIX;
/// Claude Code puts a longer text in a file and gives the agent its beginning.
const MOST_UNITS: usize = 10_000;
const NEVER: &str = "600000";

struct Claude {
    machine: Machine,
    root: String,
}

impl Claude {
    fn new(machine: Machine) -> Claude {
        let mut claude = Claude { root: String::new(), machine: machine.with("KIT_HOOKS_IDLE_MS", "60000").with("KIT_HOOKS_GONE_MS", "30000") };
        claude.root = claude.publish("aaa1111", &["hook-service", "kit-hook"]);
        let repo = claude.repo();
        claude.machine.dir.write("repo/src/a.mjs", "export const a = 1;\n");
        for args in [&["init", "-q"][..], &["add", "-A"], &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]] {
            assert!(Command::new("git").arg("-C").arg(&repo).args(args).status().unwrap().success());
        }
        claude
    }

    fn publish(&self, name: &str, programs: &[&str]) -> String {
        let read = |name: &str| (format!("{name}{EXE}"), fs::read(if name == "kit-hook" { CLIENT } else { PROGRAM }).unwrap());
        let programs: Vec<(String, Vec<u8>)> = programs.iter().map(|name| read(name)).collect();
        let named: Vec<(&str, &[u8])> = programs.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect();
        let root = self.machine.publish(&format!("a home/runtime/{name}"), &named);
        #[cfg(unix)]
        for (name, _) in &named {
            fs::set_permissions(format!("{root}/bin/{name}"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
        root
    }

    fn repo(&self) -> String {
        self.machine.dir.path("repo")
    }

    fn payload(&self, event: Event, more: Value) -> String {
        let mut payload = json!({ "session_id": "claude-1", "transcript_path": self.machine.dir.path("none.jsonl"), "cwd": self.repo(), "hook_event_name": event.name(), "permission_mode": "default" });
        payload.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        payload.to_string()
    }

    fn start(&self, event: Event, part: Option<&str>, payload: &str) -> Child {
        let session = self.machine.session("claude");
        let mut command = Command::new(format!("{}/bin/kit-hook{EXE}", self.root));
        command.args(["claude", event.name()]).args(part).env_clear().envs(self.machine.env().iter());
        command.envs(session.as_object().unwrap().iter().map(|(name, value)| (name, value.as_str().unwrap())));
        command.env("CLAUDE_KIT_BUILD_SLOT_DIR", self.machine.dir.path("slots")).env("CLAUDE_KIT_HOLDERS_DIR", self.machine.dir.path("holders"));
        command.env_remove("CLAUDE_KIT_LIVE").current_dir(self.repo());
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(payload.as_bytes()).unwrap();
        child
    }

    /// What one line printed, null for nothing.
    fn end(child: Child) -> Value {
        let done = child.wait_with_output().unwrap();
        let stdout = String::from_utf8(done.stdout).unwrap();
        assert!(done.status.success(), "{} {stdout} {}", done.status, String::from_utf8_lossy(&done.stderr));
        if stdout.is_empty() { Value::Null } else { serde_json::from_str(&stdout).unwrap_or_else(|error| panic!("{error}: {stdout}")) }
    }

    /// What the lines of an event printed, all started together.
    fn fire(&self, event: Event, more: Value) -> Vec<Value> {
        let (payload, of) = (self.payload(event, more), parts_of(event));
        let part = |number: usize| (of > 1).then(|| format!("{number}/{of}"));
        let children: Vec<Child> = (1..=of).map(|number| self.start(event, part(number).as_deref(), &payload)).collect();
        children.into_iter().map(Claude::end).collect()
    }

    fn shell(&self, event: Event, id: &str, command: &str) -> Value {
        self.fire(event, json!({ "tool_name": "Bash", "tool_use_id": id, "tool_input": { "command": command }, "tool_response": { "stdout": "", "stderr": "" } })).remove(0)
    }

    fn fallbacks(&self) -> usize {
        fs::read_to_string(self.machine.dir.path("lease/fallbacks.jsonl")).unwrap_or_default().lines().count()
    }
}

fn context(said: &Value) -> &str {
    said["hookSpecificOutput"]["additionalContext"].as_str().unwrap_or("")
}

fn refusal(said: &Value) -> &str {
    let output = &said["hookSpecificOutput"];
    if output["permissionDecision"] == "deny" { output["permissionDecisionReason"].as_str().unwrap() } else { "" }
}

#[test]
fn every_event_is_judged_and_a_long_text_comes_in_parts_that_claude_code_does_not_cut() {
    let claude = Claude::new(Machine::new());
    for source in ["startup", "compact"] {
        let said = claude.fire(Event::SessionStart, json!({ "source": source }));
        let texts: Vec<&str> = said.iter().map(context).filter(|text| !text.is_empty()).collect();
        assert!(texts.iter().all(|text| text.encode_utf16().count() < MOST_UNITS), "{source}: {:?}", texts.iter().map(|text| text.len()).collect::<Vec<_>>());
        let whole = texts.concat();
        assert!(whole.contains("STANDING RULES") && !whole.contains("NOT PRINTED") && whole.contains("PROJECT ORIENTATION") && !whole.contains("had no room"), "{source}: {whole}");
        // A new project's start fits one part; after a compaction the digest of the checks goes with it, in more.
        assert_eq!(texts.len() > 1, source == "compact", "{source}: {whole}");
        assert_eq!(whole.contains("GATE DIGEST"), source == "compact");
        claude.machine.wait_for(|place| place.live());
    }
    assert!(refusal(&claude.shell(Event::PreToolUse, "t1", "git checkout -b other")).contains("BLOCKED"));
    assert_eq!(refusal(&claude.shell(Event::PreToolUse, "t2", "git status")), "");
    let others = [
        (Event::PostToolUse, json!({ "tool_name": "Read", "tool_use_id": "r", "tool_input": { "file_path": "a" }, "tool_response": {} })),
        (Event::PostToolUseFailure, json!({ "tool_name": "Bash", "tool_use_id": "f", "tool_input": { "command": "ls" }, "error": "exit 1" })),
        (Event::UserPromptSubmit, json!({ "prompt": "Fix the lap counter." })),
        (Event::PreCompact, json!({ "trigger": "manual" })),
        (Event::SubagentStart, json!({ "agent_id": "a1", "agent_type": "Explore" })),
        (Event::SubagentStop, json!({ "agent_id": "a1", "agent_type": "Explore", "stop_hook_active": false })),
        (Event::Stop, json!({ "stop_hook_active": false })),
    ];
    for (event, more) in others {
        for said in claude.fire(event, more) {
            assert!(!said.to_string().contains(&format!("no hook of this {event} event ran")), "{said}");
        }
    }
    assert_eq!(claude.fallbacks(), 1, "only the first event, which started the service");
}

#[test]
fn a_call_that_nothing_can_judge_is_refused_and_a_turn_still_ends() {
    let mut claude = Claude::new(Machine::new());
    claude.root = claude.publish("bbb2222", &["kit-hook"]);
    let call = claude.shell(Event::PreToolUse, "t1", "git status");
    assert!(refusal(&call).starts_with("BLOCKED: no check judged this call (check-id hook-service): "), "{call}");
    let stop = claude.fire(Event::Stop, json!({ "stop_hook_active": false })).remove(0);
    assert!(stop["decision"].is_null() && stop["systemMessage"].as_str().unwrap().contains("no hook of this Stop event ran"), "{stop}");
    let broken = Claude::end(claude.start(Event::PreToolUse, None, "{\"tool_name\":"));
    assert!(refusal(&broken).contains("BLOCKED"), "{broken}");
    // Every line of a start ends, though the first one has nothing for the others.
    let start = claude.fire(Event::SessionStart, json!({ "source": "startup" }));
    assert!(start[0]["systemMessage"].as_str().unwrap().contains("no hook of this SessionStart event ran") && start[1..].iter().all(Value::is_null));
}

/// What a power cut leaves of the lease, and the lease of a service that is gone.
#[test]
fn calls_that_find_no_service_are_judged_and_one_of_them_starts_it() {
    let claude = Claude::new(Machine::new());
    let dead = json!({ "pid": 1, "port": 1, "token": "gone", "root": "gone" }).to_string();
    for damage in ["", "\0\0\0\0", &dead[..dead.len() / 2], "{\"token\":\"t\"}", "null", &dead] {
        claude.machine.dir.write("lease/service.json", damage);
        let _ = fs::remove_file(claude.machine.dir.path("lease/fallbacks.jsonl"));
        let refused = thread::scope(|scope| {
            let call = |caller: usize| claude.shell(Event::PreToolUse, &format!("c{caller}"), "git checkout -b other");
            let calls: Vec<_> = (0..4).map(|caller| scope.spawn(move || call(caller))).collect();
            calls.into_iter().map(|call| call.join().unwrap()).filter(|said| refusal(said).contains("a second branch")).count()
        });
        assert_eq!(refused, 4, "{damage:?}");
        let lease = claude.machine.wait_for(|place| place.live());
        assert!((1..=4).contains(&claude.fallbacks()), "{damage:?}: one program an event at most");
        claude.machine.dir.write("lease/off", "");
        claude.machine.wait_for(|_| std::net::TcpStream::connect(("127.0.0.1", lease.port)).is_err().then_some(()));
        fs::remove_file(claude.machine.dir.path("lease/off")).unwrap();
        let _ = fs::remove_dir_all(claude.machine.dir.path("lease/starts"));
    }
}

/// What a check keeps from before a shell command is in the memory of the service that judged its start.
#[test]
fn the_end_of_a_call_goes_to_the_service_that_judged_its_start() {
    let claude = Claude::new(Machine::new().with("KIT_HOOKS_LINGER_MS", "20000").with("KIT_HOOKS_CHECK_MS", NEVER));
    claude.fire(Event::Stop, json!({ "stop_hook_active": false }));
    let first = claude.machine.wait_for(|place| place.live());
    let command = "node scratch.js";
    assert_eq!(refusal(&claude.shell(Event::PreToolUse, "long", command)), "");
    claude.machine.dir.write("repo/src/a.mjs", "export const a = 2;\n");
    let next = claude.publish("ccc3333", &["hook-service"]);
    let mut restart = Command::new(format!("{next}/bin/hook-service{EXE}"));
    restart.args(["--root", &next, "--restart"]).env_clear().envs(claude.machine.env().iter());
    assert!(restart.status().unwrap().success());
    let second = claude.machine.place().read().unwrap();
    assert!(second.token != first.token && claude.machine.place().earlier() == [first]);

    let blame = |said: &Value| said["reason"].as_str().is_some_and(|text| text.contains("HAND WRITE") && text.contains("src/a.mjs"));
    let end = claude.shell(Event::PostToolUse, "long", command);
    assert!(blame(&end), "{end}");
    claude.shell(Event::PreToolUse, "next", command);
    let end = claude.shell(Event::PostToolUse, "next", command);
    assert!(!blame(&end), "it began with the new one: {end}");
}

/// An edit waits for another writer's build when its turn is stopped: Claude Code ends the program.
#[test]
fn a_call_whose_program_was_ended_is_given_up_in_the_service() {
    let claude = Claude::new(Machine::new());
    let dir = &claude.machine.dir;
    dir.write("repo/Cargo.toml", "[package]\nname = \"game\"\n");
    dir.write("repo/src/lib.rs", "pub mod one;\n");
    let file = dir.write("repo/src/one.rs", "pub fn x() {}\n");
    claude.fire(Event::Stop, json!({ "stop_hook_active": false }));
    claude.machine.wait_for(|place| place.live());
    let host = String::from_utf8(Command::new("hostname").output().unwrap().stdout).unwrap();
    let build = json!({ "host": host.trim(), "pid": std::process::id(), "writer": "o|x", "by": "another", "scope": [claude.repo()], "ts": "2026-01-02T03:04:00.000Z", "cwd": claude.repo(), "label": "cargo test" });
    dir.write("slots/slot-000", &build.to_string());
    let told = |event: &str| {
        let files = fs::read_dir(dir.path("claude/reap/build-log")).into_iter().flatten().flatten();
        let text: String = files.map(|file| fs::read_to_string(file.path()).unwrap()).collect();
        text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap()).find(|line| line["event"] == event)
    };
    let input = json!({ "file_path": file, "old_string": "x()", "new_string": "y()" });
    let mut edit = claude.start(Event::PreToolUse, None, &claude.payload(Event::PreToolUse, json!({ "tool_name": "Edit", "tool_use_id": "stops", "agent_id": "a1", "tool_input": input })));
    claude.machine.wait_for(|_| told("start"));
    edit.kill().unwrap();
    edit.wait().unwrap();
    let end = claude.machine.wait_for(|_| told("end"));
    assert_eq!(end["outcome"], "stopped");
}

fn median(mut times: Vec<f64>) -> String {
    times.sort_by(f64::total_cmp);
    format!("median {:.1} ms, slowest {:.1} ms", times[times.len() / 2], times[times.len() - 1])
}

/// Prints; the time of a program start is the machine's. For a number: a release build on a quiet machine.
#[test]
fn the_time_of_an_event() {
    let claude = Claude::new(Machine::new());
    claude.fire(Event::SessionStart, json!({ "source": "startup" }));
    claude.machine.wait_for(|place| place.live());
    let timed = |run: &dyn Fn(usize)| {
        let one = |turn| {
            let started = Instant::now();
            run(turn);
            started.elapsed().as_secs_f64() * 1e3
        };
        median((0..15).map(one).collect())
    };
    let events = [
        (Event::PostToolUse, json!({ "tool_name": "Read", "tool_use_id": "r", "tool_input": { "file_path": "a" }, "tool_response": {} })),
        (Event::UserPromptSubmit, json!({ "prompt": "Fix the lap counter." })),
        (Event::SubagentStart, json!({ "agent_id": "a1", "agent_type": "Explore" })),
        (Event::Stop, json!({ "stop_hook_active": false })),
        (Event::SessionStart, json!({ "source": "startup" })),
    ];
    println!("PreToolUse: {}", timed(&|turn| drop(claude.shell(Event::PreToolUse, &format!("t{turn}"), "ls"))));
    for (event, more) in &events {
        println!("{event}: {}", timed(&|_| drop(claude.fire(*event, more.clone()))));
    }
    for callers in [4, 40] {
        let started = Instant::now();
        let times: Vec<f64> = thread::scope(|scope| {
            let call = |caller: usize| {
                let (claude, started) = (&claude, Instant::now());
                assert!(refusal(&claude.shell(Event::PreToolUse, &format!("c{callers}-{caller}"), "git checkout -b other")).contains("BLOCKED"));
                started.elapsed().as_secs_f64() * 1e3
            };
            let calls: Vec<_> = (0..callers).map(|caller| scope.spawn(move || call(caller))).collect();
            calls.into_iter().map(|call| call.join().unwrap()).collect()
        });
        println!("{callers} calls at once: {}, {:.0} ms in all", median(times), started.elapsed().as_secs_f64() * 1e3);
    }
    assert_eq!(claude.fallbacks(), 1, "the service judged every one");
}
