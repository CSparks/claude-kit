//! What becomes of the door's port when the door is killed: another program may not get it while a service lives, and what is
//! posted meanwhile is judged by the next door or refused. Of Windows alone, as no other system hands a port on yet.
#![cfg(windows)]

mod doors;
mod every_address;
mod machine;
mod stand_in;

use std::fs;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use doors::{event, machine, open_door, shared, strict_machine, JSON, LOOPBACK};
use every_address::Elsewhere;
use hook_service::door::keep::{live_door, runs};
use hook_service::door::spare::{is_held, port_of_service, Spare};
use hook_service::door::DOOR;
use hook_service::http::{send, TOKEN_HEADER};
use hook_service::lease::Lease;
use hook_service::server::MOST_UNPROVED;
use machine::{kill, Machine, PROGRAM, UNLABELLED, WAIT};

const PAUSE: Duration = Duration::from_millis(1);

/// Another program at 127.0.0.1:`port`, by either way to ask for it.
fn stranger(port: u16) -> Option<TcpListener> {
    TcpListener::bind((Ipv4Addr::from(LOOPBACK), port)).ok().or_else(|| shared(LOOPBACK, port))
}

fn copy(machine: &Machine) -> String {
    machine.publish("kit/copy", &[("hook-service.exe", &fs::read(PROGRAM).unwrap())])
}

/// A service and a door, both holding the port.
fn both(machine: &mut Machine, root: &str, port: u16) -> (Lease, Lease) {
    let service = machine.start(root);
    let door = open_door(machine, root);
    assert!(is_held(&machine.place(), port), "the service holds the port as soon as the door is there");
    (service, door)
}

/// Ends what the services and doors of a test started themselves.
fn end(machine: &Machine) {
    let place = machine.place();
    if let Some(door) = place.door() {
        place.remove_door(&door);
        kill(door.pid);
    }
}

#[test]
fn no_program_gets_the_port_of_a_killed_door_and_no_event_passes_unjudged() {
    const ASKERS: usize = 4;
    const DEATHS: usize = 2;
    let (mut machine, port) = machine();
    let root = copy(&machine);
    both(&mut machine, &root, port);
    let mut elsewhere = Elsewhere::at(port, false).unwrap();
    let body = event(&machine, UNLABELLED);
    let (over, tries, got) = (AtomicBool::new(false), AtomicUsize::new(0), AtomicUsize::new(0));
    let answers = thread::scope(|scope| {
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
        scope.spawn(|| {
            while !over.load(Ordering::SeqCst) {
                tries.fetch_add(1, Ordering::SeqCst);
                got.fetch_add(usize::from(stranger(port).is_some()), Ordering::SeqCst);
                thread::sleep(PAUSE);
            }
        });
        for _ in 0..DEATHS {
            thread::sleep(Duration::from_millis(500));
            let dead = machine.place().door().unwrap();
            let killed = Instant::now();
            kill(dead.pid);
            let next = machine.wait_for(|place| place.door().filter(|door| door.pid != dead.pid));
            println!("door {} was killed, door {} is there after {:?}", dead.pid, next.pid, killed.elapsed());
        }
        thread::sleep(Duration::from_millis(500));
        over.store(true, Ordering::SeqCst);
        askers.into_iter().flat_map(|asker| asker.join().unwrap()).collect::<Vec<_>>()
    });
    end(&machine);
    // A call that was being judged goes with the door, and Claude Code refuses it.
    let (cut, judged): (Vec<_>, Vec<_>) = answers.into_iter().partition(Result::is_err);
    println!("{} events judged, {} cut off with a door; {} tries to take the port", judged.len(), cut.len(), tries.load(Ordering::SeqCst));
    assert_eq!(got.load(Ordering::SeqCst), 0, "another program got the port");
    assert!(tries.load(Ordering::SeqCst) > 100 && judged.len() > ASKERS);
    assert!(judged.iter().flatten().all(|(status, text)| *status == 200 && text.contains("\"deny\"")), "{judged:?}");
    assert!(cut.len() <= ASKERS * DEATHS, "{cut:?}");
    assert_eq!(elsewhere.connections(), 0, "a program that listens on every address got a connection");
}

#[test]
fn a_service_that_was_started_again_holds_the_port_too() {
    let (mut machine, port) = machine();
    let root = copy(&machine);
    let (service, door) = both(&mut machine, &root, port);
    kill(service.pid);
    machine.wait_for(|place| place.live().filter(|now| now.pid != service.pid));
    machine.wait_for(|place| is_held(place, port).then_some(()));
    kill(door.pid);
    assert!(stranger(port).is_none());
    let next = machine.wait_for(|place| place.door().filter(|next| next.pid != door.pid));
    assert!(next.answers() && stranger(port).is_none());
    end(&machine);
    let last = machine.place().read().unwrap();
    machine.place().remove_own(&last);
    kill(last.pid);
}

/// The leases outlive a crash, and their ports may be any program's then.
#[test]
fn a_stranger_on_the_port_of_a_stale_lease_gets_no_token_and_gives_no_port() {
    let (machine, port) = machine();
    let (place, env) = (machine.place(), machine.env());
    place.create().unwrap();
    let forged = move |post: &stand_in::Post| {
        let given = if post.path == "/hold" { serde_json::json!(port) } else { "00".into() };
        stand_in::Answer::of(serde_json::json!({ "pid": 7, "port": given }))
    };
    let lease = |pid: u32, at: &TcpListener, token: &str| Lease { pid, port: at.local_addr().unwrap().port(), token: token.into(), root: "kit".into() };
    let strangers = [port, 0, 0].map(|at| TcpListener::bind((Ipv4Addr::from(LOOPBACK), at)).unwrap());
    // Its number is another process's by now, here one that even names the door's argument.
    let mut other = std::process::Command::new("cmd").args(["/d", "/k", "rem", DOOR]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).spawn().unwrap();
    place.write_door(&lease(other.id(), &strangers[0], "token-of-the-door")).unwrap();
    place.write(&lease(7, &strangers[1], "token-of-an-earlier-service"), WAIT).unwrap();
    place.write(&lease(7, &strangers[2], "token-of-the-service"), WAIT).unwrap();
    let asked = strangers.map(|at| stand_in::hooks(at, forged));

    assert!(runs(&place.door().unwrap()), "the command line alone does not tell it from a door");
    let spare = Spare::default();
    spare.take(&place, &env);
    assert!(spare.port().is_none() && !is_held(&place, port) && port_of_service(&place, port).is_none() && live_door(&place, port).is_none());
    let _ = other.kill();
    for posts in asked {
        let posts = posts.lock().unwrap();
        assert!(!posts.is_empty() && posts.iter().all(|post| post.path == "/health"), "{posts:?}");
        assert!(posts.iter().flat_map(|post| &post.headers).all(|(name, value)| !name.eq_ignore_ascii_case(TOKEN_HEADER) && !value.contains("token-of")), "{posts:?}");
    }
}

/// The door's program is gone, so none comes up.
#[test]
fn a_call_is_refused_and_does_not_wait_when_no_door_can_start() {
    let (mut machine, port) = machine();
    let root = machine.publish("kit/copy", &[]);
    let (_, door) = both(&mut machine, &root, port);
    kill(door.pid);
    let body = event(&machine, UNLABELLED);
    for _ in 0..3 {
        let asked = Instant::now();
        let answer = send(port, "POST", "/claude/PreToolUse", &[JSON], &body, WAIT);
        println!("{:?} after {:?}", answer.as_ref().map_err(std::io::Error::kind), asked.elapsed());
        assert!(answer.is_err() && asked.elapsed() < WAIT / 2, "{answer:?}");
        assert!(stranger(port).is_none());
    }
}

/// What remains: with the door and every service gone nothing holds the port.
#[test]
fn the_port_is_free_once_the_door_and_the_service_are_both_killed() {
    let (mut machine, port) = machine();
    let root = machine.publish("kit/copy", &[]);
    let (service, door) = both(&mut machine, &root, port);
    kill(service.pid);
    kill(door.pid);
    assert!(stranger(port).is_some());
}

/// Who may ask nothing reaches both by their ports alone: it fills them up with half requests and sends what is none.
#[test]
fn a_program_that_is_not_on_record_can_end_neither_by_what_it_sends() {
    use std::io::Write;
    let (mut machine, port) = strict_machine();
    let root = copy(&machine);
    let (service, door) = both(&mut machine, &root, port);
    let half = format!("POST /claude/PreToolUse HTTP/1.1\r\nx: {}", "a".repeat(31 * 1024));
    let many = format!("GET /health HTTP/1.1\r\n{}\r\n", "x: y\r\n".repeat(1_000));
    let own = |port: u16, rest: &str| format!("{rest}\r\nhost: 127.0.0.1:{port}\r\ncontent-type: application/json\r\n\r\n");
    for lease in [&door, &service] {
        let odd = [
            many.clone().into_bytes(),
            vec![0xff; 40 * 1024],
            "é".repeat(20 * 1024).into_bytes(),
            own(lease.port, "POST /claude/PreToolUse/9999999999999999999999/0 HTTP/1.1\r\ncontent-length: 99999999999999999999999").into_bytes(),
            own(lease.port, "POST /share/-1 HTTP/1.1\r\nx-kit-nonce: é").into_bytes(),
        ];
        for text in odd.iter().cycle().take(200) {
            let mut stream = TcpStream::connect((Ipv4Addr::from(LOOPBACK), lease.port)).unwrap();
            // It may close before it has read all.
            let _ = stream.write_all(text);
        }
        let held: Vec<_> = (0..MOST_UNPROVED * 2)
            .filter_map(|_| {
                let mut stream = TcpStream::connect((Ipv4Addr::from(LOOPBACK), lease.port)).ok()?;
                stream.write_all(half.as_bytes()).ok()?;
                Some(stream)
            })
            .collect();
        println!("{} half requests were sent to process {}", held.len(), lease.pid);
    }
    let started = Instant::now();
    while !(door.answers() && service.answers()) {
        assert!(started.elapsed() < WAIT, "one of them answers no more");
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!((machine.place().door(), machine.place().read()), (Some(door), Some(service)));
    assert!(stranger(port).is_none());
}

/// No connection goes to a listener of every address, however many wait for the one of 127.0.0.1.
#[test]
fn a_full_queue_overflows_to_no_other_program() {
    let own = TcpListener::bind((Ipv4Addr::from(LOOPBACK), 0)).unwrap();
    let port = own.local_addr().unwrap().port();
    let mut elsewhere = Elsewhere::at(port, false).unwrap();
    let address = SocketAddr::from((LOOPBACK, port));
    let mut waiting = Vec::new();
    let refused = loop {
        match TcpStream::connect_timeout(&address, Duration::from_secs(3)) {
            Ok(stream) => waiting.push(stream),
            Err(error) => break error,
        }
        assert!(waiting.len() < 10_000, "the queue has no end");
    };
    println!("{} connections wait, the next: {refused}", waiting.len());
    assert_eq!(elsewhere.connections(), 0);
    drop((own, waiting));
    let _next = TcpStream::connect_timeout(&address, WAIT).unwrap();
    assert_eq!(elsewhere.connections(), 1, "with nobody at 127.0.0.1 it gets them, so none would have gone unseen");
}
