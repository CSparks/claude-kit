//! One publish at a time: who holds the lock is named, and a holder that is gone holds nothing.

mod place;

use std::fs;

use kit_base::iso_time::iso_string;
use kit_base::Clock;
use kit_broker::lock::hostname;
use place::{waiting_program, Place, Running};
use serde_json::{json, Value};

const DEAD_PID: u32 = 2_147_483_646;
const MINUTES: i64 = 7;

fn locked(place: &Place, holder: &Value) -> Option<String> {
    place.dir.write("runtime/publish.lock", &holder.to_string());
    let answer = place.publish(&[]);
    (answer.code != 0).then_some(answer.stderr)
}

#[test]
fn a_running_publish_keeps_another_out_and_is_named() {
    let place = Place::new("publish-lock");
    let sha = place.published();
    let next = place.commit();
    // The last word makes its command line one of a publisher.
    let own = Running::start(std::env::current_exe().unwrap(), &["waits_for_its_input", "--ignored", "publish"]);
    let since = iso_string(Clock::system().now_ms - MINUTES * 60_000);
    let holder = json!({ "pid": own.pid(), "host": hostname(), "since": since, "cwd": "D:/other project", "command": "recorded", "parentPid": 4 });
    let said = locked(&place, &holder).unwrap();
    let parent = format!("; parent pid {} \"", std::process::id());
    for part in ["another publish holds ", &format!("(pid {}; since {since}, {MINUTES} min ago; command \"", own.pid()), "waits_for_its_input", "; started in D:/other project; ", &parent, "; wait for it to finish"] {
        assert!(said.contains(part), "{part} is not in {said}");
    }
    assert_eq!(place.current(), sha);
    let held: Value = serde_json::from_str(&fs::read_to_string(place.dir.path("runtime/publish.lock")).unwrap()).unwrap();
    assert_eq!(held, holder, "the lock of the other stays");
    assert_eq!(place.back().code, 1, "a step back is kept out too");
    drop(own);
    assert_eq!((place.publish(&[]).code, place.current()), (0, next));
    assert!(!fs::exists(place.dir.path("runtime/publish.lock")).unwrap());
}

#[test]
fn a_lock_no_publish_holds_is_taken_over() {
    let place = Place::new("publish-lock-left");
    place.published();
    let other = Running::start(waiting_program(), &[]);
    let now = iso_string(Clock::system().now_ms);
    for (pid, host) in [(DEAD_PID, hostname()), (other.pid(), hostname()), (std::process::id(), "another machine".to_string())] {
        assert_eq!(locked(&place, &json!({ "pid": pid, "host": host, "since": now })), None, "{pid} on {host}");
    }
    assert_eq!(locked(&place, &json!("no record")), None);
}

#[test]
fn a_publish_that_fails_lets_go_of_the_lock() {
    let place = Place::new("publish-lock-red");
    let answer = place.publish(&[]);
    assert!(answer.code == 1 && answer.stderr.contains("git rev-parse failed in "), "a repository without a commit: {answer:?}");
    assert!(!fs::exists(place.dir.path("runtime/publish.lock")).unwrap());
}

/// A program the tests above start, not a test.
#[test]
#[ignore = "a program another test starts"]
fn waits_for_its_input() {
    let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
}
