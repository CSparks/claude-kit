//! A check that judges nothing gets one ticket, which tells nothing of the call, and no event waits while it is filed.

mod common;

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use common::{Service, WAIT};
use hook_core::{Answer, Call, Check, Verdict};
use serde_json::{json, Value};

const SECRET: &str = "a-secret-of-the-command";

/// Crashes in one session, gives an error in another and passes its limit in any other. Its texts quote the call.
struct Fails;

impl Check for Fails {
    fn name(&self) -> &'static str {
        "workflow-gate"
    }

    fn check_id(&self) -> &'static str {
        "fails"
    }

    fn run(&self, call: &Call) -> Verdict {
        let script = call.payload.tool_input()["script"].as_str().unwrap();
        match call.payload.session_id() {
            "crash" => panic!("lost {script}"),
            "error" => return Err(format!("no table {script}").into()),
            _ => std::thread::sleep(call.time_left() + Duration::from_millis(50)),
        }
        Ok(Answer::pass().note(script))
    }
}

/// The filer: it takes the tickets and is held until the test lets go.
struct Filer {
    tickets: Mutex<Vec<Value>>,
    free: Mutex<bool>,
    changed: Condvar,
}

static FILER: Filer = Filer { tickets: Mutex::new(Vec::new()), free: Mutex::new(false), changed: Condvar::new() };

fn file(call: &Call, tickets: &[Value]) -> Vec<String> {
    call.env.count_start();
    // A hook that often runs into its limit also has its time reviewed; that ticket is another test's.
    let own = tickets.iter().filter(|ticket| !ticket["shape"].as_str().unwrap().starts_with("hook-excess:"));
    FILER.tickets.lock().unwrap().extend(own.cloned());
    FILER.changed.notify_all();
    drop(FILER.changed.wait_while(FILER.free.lock().unwrap(), |free| !*free).unwrap());
    tickets.iter().map(|_| "KIT-T900".to_string()).collect()
}

#[test]
fn a_hook_that_fails_again_and_again_gets_one_ticket_a_cause_and_no_event_waits_for_it() {
    let service = Service::with(vec![&Fails], file);
    let ask = |session: &str| {
        let payload = json!({ "hook_event_name": "PreToolUse", "session_id": session, "tool_name": "Workflow", "tool_input": { "script": SECRET } });
        service.send_with("repo", &payload, &[("CLAUDE_KIT_HOOK_LIMIT_MS", "50")]).unwrap()
    };
    // The filer holds every ticket all this time, so an event that waited for it would have no answer.
    for _ in 0..5 {
        assert!(ask("crash")["stderr"].as_str().unwrap().contains("lost"));
        assert!(ask("slow")["stderr"].as_str().unwrap().contains("was left behind"));
        assert!(ask("error")["stdout"].as_str().unwrap().contains("KIT FAULT (workflow-gate): the fails check threw and was SKIPPED"));
    }
    let causes = ["gate-check-error:workflow-gate:fails", "hook-error:workflow-gate.mjs:crash", "hook-error:workflow-gate.mjs:time-limit"];
    let tickets = FILER.tickets.lock().unwrap();
    let (tickets, waited) = FILER.changed.wait_timeout_while(tickets, WAIT, |tickets| tickets.len() < causes.len()).unwrap();
    assert!(!waited.timed_out(), "{tickets:?}");
    let mut shapes: Vec<&str> = tickets.iter().map(|ticket| ticket["shape"].as_str().unwrap()).collect();
    shapes.sort_unstable();
    assert_eq!(shapes, causes);
    let public = json!(*tickets).to_string();
    assert!(!public.contains(SECRET) && public.contains("hook workflow-gate.mjs crashed at") && public.contains("tests/failures.rs:"), "{public}");
    drop(tickets);
    *FILER.free.lock().unwrap() = true;
    FILER.changed.notify_all();

    // What was said stays on the machine, and the filing program is in the times.
    let started = Instant::now();
    let kept = || std::fs::read_to_string(service.dir.path("failures.jsonl")).unwrap_or_default();
    while kept().lines().count() < causes.len() {
        assert!(started.elapsed() < WAIT, "{}", kept());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(kept().contains(&format!("lost {SECRET}")) && kept().contains(&format!("no table {SECRET}")));
    service.server.host.meter.times.flush();
    let times = hook_service::times::printed(&service.dir.path("times.jsonl"));
    assert!(times.contains("(filing tickets)"), "{times}");
}
