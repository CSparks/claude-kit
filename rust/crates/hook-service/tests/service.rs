//! The built service as a process of its own, asked over its port.

mod machine;

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use hook_service::http::TOKEN_HEADER;
use hook_service::lease::Lease;
use hook_service::proof;
use hook_service::server::MOST_UNPROVED;
use machine::{ask, kit_root, Machine, UNLABELLED};
use serde_json::json;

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

/// Three programs, one after the other.
#[test]
fn a_session_with_the_service_switched_off_hears_once_that_the_database_is_not_kept_level() {
    let machine = Machine::new();
    machine.place().create().unwrap();
    machine.dir.write("lease/off", "");
    let notice = |session: &str| {
        machine.dir.write("request.json", &machine.body(session, "return 1;"));
        let input = fs::File::open(machine.dir.path("request.json")).unwrap();
        let done = machine.command(&kit_root()).env("CLAUDE_KIT_TURN_STATE", machine.dir.path("state")).arg("--answer").stdin(input).stdout(Stdio::piped()).output().unwrap();
        serde_json::from_slice::<serde_json::Value>(&done.stdout).unwrap()["notice"].as_str().unwrap_or("").to_string()
    };
    assert!(notice("s1").contains("is not brought level"));
    assert_eq!(notice("s1"), "");
    assert!(notice("s2").contains("is not brought level"));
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
fn an_event_no_hook_is_wired_to_is_unknown() {
    let mut machine = Machine::new();
    let lease = machine.start(&kit_root());
    assert_eq!(ask(&lease, "Setup", &machine.body("s1", "return 1;")).unwrap().0, 404);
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
