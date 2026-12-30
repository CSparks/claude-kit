//! The door of the built service, asked as Claude Code asks it: whom it answers, and that no event finds the port closed while
//! the door of the next copy takes over.

mod machine;

use std::fs;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use hook_service::door::{DOOR, PORT_ENV};
use hook_service::http::send;
use hook_service::lease::Lease;
use hook_service::start::TAKE_OVER;
use machine::{Machine, PROGRAM, UNLABELLED, WAIT};
use serde_json::{json, Value};

const JSON: (&str, &str) = ("content-type", "application/json");
const EXE: &str = std::env::consts::EXE_SUFFIX;

fn machine() -> (Machine, u16) {
    let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    (Machine::new().with(PORT_ENV, &port.to_string()), port)
}

/// Starts the door of a copy, which needs no service: it has one started.
fn open_door(machine: &mut Machine, root: &str) -> Lease {
    let child = machine.command(root).args([DOOR, TAKE_OVER]).spawn().unwrap();
    let process = child.id();
    machine.children.push(child);
    machine.wait_for(|place| place.door().filter(|door| door.pid == process))
}

fn event(machine: &Machine, script: &str) -> String {
    let input = json!({ "script": script });
    json!({ "hook_event_name": "PreToolUse", "session_id": "one", "cwd": machine.dir.path("repo"), "tool_name": "Workflow", "tool_use_id": "toolu_1", "tool_input": input }).to_string()
}

#[test]
fn it_judges_what_claude_code_posts_and_refuses_a_page_in_a_browser() {
    let (mut machine, port) = machine();
    let root = machine::kit_root();
    machine.start(&root);
    open_door(&mut machine, &root);
    let post = |path: &str, headers: &[(&str, &str)], body: &str| send(port, "POST", path, headers, body, WAIT).unwrap();

    let (status, text) = post("/claude/PreToolUse", &[JSON], &event(&machine, UNLABELLED));
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((status, answer["hookSpecificOutput"]["permissionDecision"].as_str()), (200, Some("deny")), "{text}");
    assert!(!text.contains("hook-service)"), "a check refused it, not the want of one: {text}");
    let (status, text) = post("/claude/PreToolUse", &[JSON], "{\"half\":");
    assert!(status == 200 && text.contains("no check judged this call"), "{text}");

    let body = event(&machine, "x");
    for headers in [&[JSON, ("origin", "https://example.org")][..], &[("content-type", "text/plain")], &[]] {
        assert_eq!(post("/claude/PreToolUse", headers, &body).0, 403, "{headers:?}");
    }
    assert_eq!(post("/leave", &[JSON], "").0, 403, "that needs the token");
    assert_eq!(post("/claude/NoSuchEvent", &[JSON], &body).0, 403);
}

#[test]
fn a_page_that_reaches_the_port_under_another_name_is_refused() {
    use std::io::{Read, Write};
    let (mut machine, port) = machine();
    open_door(&mut machine, &machine::kit_root());
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(stream, "POST /claude/Stop HTTP/1.1\r\nhost: evil.example:{port}\r\ncontent-type: application/json\r\ncontent-length: 2\r\n\r\n{{}}").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
}

/// Has the askers stop however the test ends.
struct Ends<'a>(&'a AtomicBool);

impl Drop for Ends<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[cfg(windows)]
#[test]
fn no_event_finds_the_port_closed_while_the_next_door_takes_over() {
    const ASKERS: usize = 6;
    let (mut machine, port) = machine();
    let program = fs::read(PROGRAM).unwrap();
    let name = format!("hook-service{EXE}");
    let roots = ["kit/aaa1111", "kit/bbb2222", "kit/ccc3333"].map(|below| machine.publish(below, &[(&name, &program)]));
    machine.start(&roots[0]);
    let first = open_door(&mut machine, &roots[0]);
    let body = event(&machine, UNLABELLED);
    let (over, begun) = (AtomicBool::new(false), Instant::now());
    let (asked, doors) = thread::scope(|scope| {
        let _ends = Ends(&over);
        let askers: Vec<_> = (0..ASKERS)
            .map(|_| {
                scope.spawn(|| {
                    let mut answers = Vec::new();
                    while !over.load(Ordering::SeqCst) {
                        answers.push(send(port, "POST", "/claude/PreToolUse", &[JSON], &body, WAIT));
                    }
                    answers
                })
            })
            .collect();
        // Requests no check looks at, so that many fall into the moment of each change.
        let quick: Vec<_> = (0..ASKERS)
            .map(|_| {
                scope.spawn(|| {
                    let (mut answered, mut missed) = (0, Vec::new());
                    while !over.load(Ordering::SeqCst) {
                        match send(port, "POST", "/claude/none", &[JSON], "{}", WAIT) {
                            Ok((403, _)) => answered += 1,
                            other => missed.push(format!("{:?} {other:?}", begun.elapsed())),
                        }
                        // Each request takes one of the machine's few thousand free ports for minutes.
                        thread::sleep(Duration::from_millis(15));
                    }
                    (answered, missed)
                })
            })
            .collect();
        thread::sleep(Duration::from_millis(500));
        let doors = [&roots[1], &roots[2]].map(|root| {
            let door = open_door(&mut machine, root);
            println!("{:?} process {} is the door", begun.elapsed(), door.pid);
            thread::sleep(Duration::from_millis(500));
            door
        });
        over.store(true, Ordering::SeqCst);
        let (answered, missed) = quick.into_iter().map(|asker| asker.join().unwrap()).fold((0, Vec::new()), |(all, mut lost), (answered, missed): (usize, Vec<String>)| {
            lost.extend(missed);
            (all + answered, lost)
        });
        println!("{answered} quick requests answered over two changes of the door, {} missed", missed.len());
        assert!(answered > 100 && missed.is_empty(), "{answered}, missed {:#?}", missed.iter().take(20).collect::<Vec<_>>());
        (askers.into_iter().flat_map(|asker| asker.join().unwrap()).collect::<Vec<_>>(), doors)
    });
    let missed: Vec<_> = asked.iter().filter(|answer| !answer.as_ref().is_ok_and(|(status, text)| *status == 200 && text.contains("\"deny\""))).collect();
    println!("{} events over two changes of the door, {} missed", asked.len(), missed.len());
    assert!(missed.is_empty(), "{} of {} missed: {:?}", missed.len(), asked.len(), missed[0]);
    assert!(asked.len() >= ASKERS);
    assert_eq!(machine.place().door().as_ref(), Some(&doors[1]));
    let old = machine.children.iter_mut().find(|child| child.id() == first.pid).unwrap();
    let started = Instant::now();
    while old.try_wait().unwrap().is_none() {
        assert!(started.elapsed() < WAIT, "the first door does not end");
        thread::sleep(Duration::from_millis(20));
    }
}
