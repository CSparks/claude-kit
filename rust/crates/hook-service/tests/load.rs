//! Many callers at once: one session's stuck checks delay no other, and what the load costs.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::load::{level, print, CALLERS};
use common::{with_stand_ins, Service, WAIT};
use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_service::hooks::ported;
use serde_json::{json, Value};

const REQUESTS: usize = 1_200;
/// Callers, requests of each and the pause between them: about ten times the pace of the busiest agents measured
/// (`hook_core::budget`), where the other rows show what the service can take at most.
const PACED: (usize, usize, Duration) = (40, 18, Duration::from_millis(100));
const TOOLS: [&str; 3] = ["Bash", "Edit", "Read"];
/// The files of the repo whose writing calls are measured, and those of one folder.
const FILES: (usize, usize) = (3_000, 20);
/// A writing call costs more than a reading one, so fewer of them fill a level.
const WRITING_REQUESTS: usize = 240;
/// As [`PACED`]: 40 agents, each with a writing call every other second.
const WRITERS: (usize, usize, Duration) = (40, 12, Duration::from_secs(1));

/// Each caller edits a file of its own, since holder-beat refuses two agents on one file. Each pair of turns is one call: what comes before it and what comes after it. A call's id is used once, so `row` tells
/// the calls of one level from those of the others.
fn payload(row: &str, caller: usize, turn: usize, bash: &str) -> Value {
    let event = ["PreToolUse", "PostToolUse"][turn % 2];
    let (tool, input) = match TOOLS[turn / 2 % TOOLS.len()] {
        _ if !bash.is_empty() => ("Bash", json!({ "command": bash })),
        "Bash" => ("Bash", json!({ "command": format!("cd src && ls part-{caller}-{} 2>&1 | tail -5", turn / 2) })),
        "Edit" => ("Edit", json!({ "file_path": format!("src/own-{caller}.rs"), "old_string": "a line\n".repeat(40), "new_string": format!("line {turn}\n").repeat(40) })),
        tool => (tool, json!({ "file_path": format!("src/part-{turn}.rs") })),
    };
    json!({
        "hook_event_name": event, "session_id": format!("s{}", caller % 5), "agent_id": format!("a{caller}"),
        "tool_name": tool, "tool_input": input, "tool_use_id": format!("{row}-{caller}-{}", turn / 2),
    })
}

/// Holds every event of the session `stuck` until the test lets go; the test learns of each one it holds.
struct Holds {
    entered: AtomicUsize,
    open: Mutex<bool>,
    opened: Condvar,
}

static HOLDS: Holds = Holds { entered: AtomicUsize::new(0), open: Mutex::new(false), opened: Condvar::new() };

impl Holds {
    fn wait_for(&self, count: usize) {
        until(|| self.entered.load(Ordering::SeqCst) >= count, "every stuck event is in its check");
    }

    fn let_go(&self) {
        *self.open.lock().unwrap() = true;
        self.opened.notify_all();
    }
}

impl Check for Holds {
    fn name(&self) -> &'static str {
        "workflow-gate"
    }

    fn check_id(&self) -> &'static str {
        "holds"
    }

    fn run(&self, call: &Call) -> Verdict {
        if call.payload.session_id() == "stuck" {
            self.entered.fetch_add(1, Ordering::SeqCst);
            drop(self.opened.wait_while(self.open.lock().unwrap(), |open| !*open).unwrap());
        }
        Ok(Answer::refuse(call.payload.session_id()))
    }
}

fn until(done: impl Fn() -> bool, what: &str) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < WAIT, "not reached: {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

/// More than the processors of any machine and than the places of any pool sized by them.
const STUCK: usize = 100;

#[test]
fn stuck_checks_of_one_session_hold_up_no_other() {
    let service = Service::with(vec![&HOLDS], |_, _| Vec::new());
    let ask = |session: &str, limit_ms: &str| {
        let payload = json!({ "hook_event_name": "PreToolUse", "session_id": session, "tool_name": "Workflow", "tool_input": { "script": "x" } });
        service.send_with("repo", &payload, &[("CLAUDE_KIT_HOOK_LIMIT_MS", limit_ms)]).unwrap()
    };
    let answered = |session: &str| assert_eq!(ask(session, "20000")["stderr"], session);
    let abandoned = || service.health().unwrap()["abandoned"].as_u64().unwrap();
    thread::scope(|scope| {
        let left: Vec<_> = (0..STUCK).map(|_| scope.spawn(|| ask("stuck", "50"))).collect();
        for one in left {
            let answer = one.join().unwrap();
            assert!(answer["status"] == 0 && answer["stderr"].as_str().unwrap().contains("was left behind"), "{answer}");
        }
        assert_eq!(abandoned(), STUCK as u64);
        answered("free");

        let waiting: Vec<_> = (0..STUCK).map(|_| scope.spawn(|| ask("stuck", "20000"))).collect();
        HOLDS.wait_for(2 * STUCK);
        answered("free");
        assert!(waiting.iter().all(|one| !one.is_finished()), "they were stuck all the while");
        HOLDS.let_go();
        waiting.into_iter().for_each(|one| assert_eq!(one.join().unwrap()["stderr"], "stuck"));
    });
    until(|| abandoned() == 0, "what was left behind ended");
}

fn service() -> Service {
    let events: Vec<(Event, &str)> = TOOLS.into_iter().flat_map(|tool| [(Event::PreToolUse, tool), (Event::PostToolUse, tool)]).collect();
    Service::with(with_stand_ins(ported(), &events), |_, tickets| tickets.iter().map(|_| String::new()).collect())
}

/// The processor time holds the callers' own, which the health rows show; the threads are those above the count
/// before the level and the callers. Hooks with no port are stand-ins, so the threads are those of every hook ported.
#[test]
#[ignore = "a measurement: run alone, by name, with --release"]
fn what_many_callers_at_once_cost() {
    let service = service();
    service.repo("other");
    let own = "a line\n".repeat(80);
    (0..CALLERS.into_iter().max().unwrap()).for_each(|caller| ["repo", "other"].iter().for_each(|repo| drop(service.dir.write(&format!("{repo}/src/own-{caller}.rs"), &own))));
    let ask = |row: &str, caller: usize, turn: usize| {
        service.send(["repo", "other"][caller % 2], &payload(row, caller, turn, "")).is_ok_and(|answer| answer["status"] == 0)
    };
    (0..12).for_each(|turn| assert!(ask("first", 0, turn), "turn {turn}"));
    for callers in CALLERS {
        print("health", callers, &level(callers, REQUESTS, Duration::ZERO, |_, _| service.health().is_ok()));
        print("events", callers, &level(callers, REQUESTS, Duration::ZERO, |caller, turn| ask(&callers.to_string(), caller, turn)));
    }
    print("paced", PACED.0, &level(PACED.0, PACED.0 * PACED.1, PACED.2, |caller, turn| ask("paced", caller, turn)));
    service.print_times();
}

/// Shell calls that can write, all in one repo of [`FILES`], so each has the repo listed before and after it. When it
/// `writes`, every call changes a file of its own, so git is asked too.
fn calls_in_a_large_repo(what: &str, writes: bool) {
    let service = service();
    service.repo("large");
    let file = |at: usize| format!("large/src/part-{}/file-{at}.rs", at / FILES.1);
    (0..FILES.0).for_each(|at| drop(service.dir.write(&file(at), "pub const ONE: u32 = 1;\n")));
    service.commit("large");
    let ask = |row: &str, caller: usize, turn: usize| {
        if writes && turn % 2 == 1 {
            service.dir.write(&file(caller), &format!("// {row}\npub const ONE: u32 = {turn};\n"));
        }
        service.send("large", &payload(row, caller, turn, &format!("node tools/gen.mjs --part {caller}-{}", turn / 2))).is_ok()
    };
    (0..4).for_each(|turn| assert!(ask("first", 0, turn), "turn {turn}"));
    for callers in CALLERS {
        let row = format!("{what}{callers}");
        print(what, callers, &level(callers, WRITING_REQUESTS, Duration::ZERO, |caller, turn| ask(&row, caller, turn)));
    }
    print("paced", WRITERS.0, &level(WRITERS.0, WRITERS.0 * WRITERS.1, WRITERS.2, |caller, turn| ask("paced", caller, turn)));
    service.print_times();
}

#[test]
#[ignore = "a measurement: run alone, by name, with --release"]
fn what_calls_that_could_write_cost_in_a_large_repo() {
    calls_in_a_large_repo("could", false);
}

#[test]
#[ignore = "a measurement: run alone, by name, with --release"]
fn what_calls_that_wrote_cost_in_a_large_repo() {
    calls_in_a_large_repo("wrote", true);
}
