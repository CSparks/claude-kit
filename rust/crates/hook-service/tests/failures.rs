//! A check that judges nothing gets one ticket, and no event waits while it is filed.

mod common;

use std::sync::{Condvar, Mutex};
use std::time::Duration;

use common::{Service, WAIT};
use hook_core::{Answer, Call, Check, Verdict};
use serde_json::{json, Value};

/// Crashes in one session and passes its limit in any other.
struct Fails;

impl Check for Fails {
    fn name(&self) -> &'static str {
        "workflow-gate"
    }

    fn check_id(&self) -> &'static str {
        "fails"
    }

    fn run(&self, call: &Call) -> Verdict {
        if call.payload.session_id() == "crash" {
            panic!("lost");
        }
        std::thread::sleep(call.time_left() + Duration::from_millis(50));
        Ok(Answer::pass())
    }
}

/// The filer: it takes the tickets and is held until the test lets go.
struct Filer {
    shapes: Mutex<Vec<String>>,
    free: Mutex<bool>,
    changed: Condvar,
}

static FILER: Filer = Filer { shapes: Mutex::new(Vec::new()), free: Mutex::new(false), changed: Condvar::new() };

fn file(_: &Call, tickets: &[Value]) -> Vec<String> {
    // A hook that often runs into its limit also has its time reviewed; that ticket is another test's.
    let shapes = tickets.iter().map(|ticket| ticket["shape"].as_str().unwrap().to_string()).filter(|shape| shape.starts_with("hook-error:"));
    FILER.shapes.lock().unwrap().extend(shapes);
    FILER.changed.notify_all();
    drop(FILER.changed.wait_while(FILER.free.lock().unwrap(), |free| !*free).unwrap());
    tickets.iter().map(|_| "KIT-T900".to_string()).collect()
}

#[test]
fn a_hook_that_fails_again_and_again_gets_one_ticket_a_cause_and_no_event_waits_for_it() {
    let service = Service::with(vec![&Fails], file);
    let ask = |session: &str| {
        let payload = json!({ "hook_event_name": "PreToolUse", "session_id": session, "tool_name": "Workflow", "tool_input": { "script": "x" } });
        service.send_with("repo", &payload, &[("CLAUDE_KIT_HOOK_LIMIT_MS", "50")]).unwrap()
    };
    // The filer holds every ticket all this time, so an event that waited for it would have no answer.
    for _ in 0..5 {
        assert!(ask("crash")["stderr"].as_str().unwrap().contains("lost"));
        assert!(ask("slow")["stderr"].as_str().unwrap().contains("was left behind"));
    }
    let shapes = FILER.shapes.lock().unwrap();
    let (mut shapes, waited) = FILER.changed.wait_timeout_while(shapes, WAIT, |shapes| shapes.len() < 2).unwrap();
    assert!(!waited.timed_out(), "{shapes:?}");
    shapes.sort();
    assert_eq!(*shapes, ["hook-error:workflow-gate.mjs:crash", "hook-error:workflow-gate.mjs:time-limit"]);
    drop(shapes);
    *FILER.free.lock().unwrap() = true;
    FILER.changed.notify_all();
}
