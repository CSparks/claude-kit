//! Many callers at once: one session's stuck checks delay no other, and what the load costs.

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Barrier, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::{with_stand_ins, Service, WAIT};
use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_service::hooks::ported;
use hook_service::times;
use serde_json::{json, Value};

const CALLERS: [usize; 4] = [1, 4, 20, 40];
const REQUESTS: usize = 1_200;
/// Callers, requests of each and the pause between them: about ten times the pace of the busiest agents measured
/// (`hook_core::budget`), where the other rows show what the service can take at most.
const PACED: (usize, usize, Duration) = (40, 18, Duration::from_millis(100));
const TOOLS: [&str; 3] = ["Bash", "Edit", "Read"];

/// The threads this process has and the processor time it used.
#[cfg(windows)]
mod machine {
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetProcessTimes};

    pub fn threads() -> usize {
        // SAFETY: the entry states its own size, and the snapshot is closed once.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = Process32FirstW(snapshot, &mut entry);
            while found != 0 && entry.th32ProcessID != GetCurrentProcessId() {
                found = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
            if found == 0 { 0 } else { entry.cntThreads as usize }
        }
    }

    pub fn cpu() -> Duration {
        let ticks = |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        // SAFETY: four structures of plain numbers, and the handle of this process needs no closing.
        let (kernel, user) = unsafe {
            let mut times: [FILETIME; 4] = std::mem::zeroed();
            let [made, ended, kernel, user] = &mut times;
            GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user);
            (times[2], times[3])
        };
        Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
    }
}

#[cfg(not(windows))]
mod machine {
    pub fn threads() -> usize {
        0
    }

    pub fn cpu() -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

fn payload(caller: usize, turn: usize) -> Value {
    let event = ["PreToolUse", "PostToolUse"][turn % 2];
    let (tool, input) = match TOOLS[turn / 2 % TOOLS.len()] {
        "Bash" => ("Bash", json!({ "command": format!("cd src && cargo check -p crate-{caller}-{turn} 2>&1 | tail -5") })),
        "Edit" => ("Edit", json!({ "file_path": "src/lib.rs", "old_string": "a line\n".repeat(40), "new_string": format!("line {turn}\n").repeat(40) })),
        tool => (tool, json!({ "file_path": format!("src/part-{turn}.rs") })),
    };
    json!({
        "hook_event_name": event, "session_id": format!("s{}", caller % 5), "agent_id": format!("a{caller}"),
        "tool_name": tool, "tool_input": input, "tool_use_id": format!("t{caller}-{turn}"),
    })
}

struct Level {
    /// Milliseconds from the request to the answer, sorted.
    waited: Vec<f64>,
    unanswered: usize,
    threads: usize,
    cpu: Duration,
    whole: Duration,
}

/// Every caller sends its next request `pause` after the last answer.
fn level(callers: usize, requests: usize, pause: Duration, ask: impl Fn(usize, usize) -> bool + Sync) -> Level {
    let (start, over) = (Barrier::new(callers + 1), AtomicBool::new(false));
    let unanswered = AtomicUsize::new(0);
    let idle = machine::threads();
    let mut found = Level { waited: Vec::new(), unanswered: 0, threads: 0, cpu: machine::cpu(), whole: Duration::ZERO };
    thread::scope(|scope| {
        let (start, over, unanswered, ask) = (&start, &over, &unanswered, &ask);
        let asking: Vec<_> = (0..callers)
            .map(|caller| {
                scope.spawn(move || {
                    start.wait();
                    let timed = |turn| {
                        let started = Instant::now();
                        unanswered.fetch_add(usize::from(!ask(caller, turn)), Ordering::Relaxed);
                        let waited = started.elapsed().as_secs_f64() * 1e3;
                        thread::sleep(pause);
                        waited
                    };
                    (0..requests / callers).map(timed).collect::<Vec<f64>>()
                })
            })
            .collect();
        let peak = scope.spawn(move || {
            let mut peak = 0;
            while !over.load(Ordering::Relaxed) {
                peak = peak.max(machine::threads());
                thread::sleep(Duration::from_millis(1));
            }
            peak
        });
        start.wait();
        let started = Instant::now();
        found.waited = asking.into_iter().flat_map(|caller| caller.join().unwrap()).collect();
        found.whole = started.elapsed();
        over.store(true, Ordering::Relaxed);
        found.threads = peak.join().unwrap().saturating_sub(idle + callers + 1);
    });
    found.cpu = machine::cpu() - found.cpu;
    found.unanswered = unanswered.into_inner();
    found.waited.sort_by(f64::total_cmp);
    found
}

fn print(what: &str, callers: usize, level: &Level) {
    let (count, at) = (level.waited.len(), |part: f64| level.waited[((level.waited.len() as f64 * part) as usize).min(level.waited.len() - 1)]);
    println!(
        "{what:<8} {callers:>3} callers: median {:>6.2}, p90 {:>6.2}, p99 {:>6.2}, max {:>7.2} ms; {:>4} threads at the peak; {:>5.2} ms CPU a request, {:>4.1} cores busy; {:>5.0} requests/s; {} unanswered",
        at(0.5),
        at(0.9),
        at(0.99),
        at(1.0),
        level.threads,
        level.cpu.as_secs_f64() * 1e3 / count as f64,
        level.cpu.as_secs_f64() / level.whole.as_secs_f64(),
        count as f64 / level.whole.as_secs_f64(),
        level.unanswered
    );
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

/// The processor time holds the callers' own, which the health rows show; the threads are those above the count
/// before the level and the callers. Hooks with no port are stand-ins, so the threads are those of every hook ported.
#[test]
#[ignore = "a measurement: run alone, by name, with --release"]
fn what_many_callers_at_once_cost() {
    let events: Vec<(Event, &str)> = TOOLS.into_iter().flat_map(|tool| [(Event::PreToolUse, tool), (Event::PostToolUse, tool)]).collect();
    let service = Service::with(with_stand_ins(ported(), &events), |_, tickets| tickets.iter().map(|_| String::new()).collect());
    service.repo("other");
    let ask = |caller: usize, turn: usize| service.send(["repo", "other"][caller % 2], &payload(caller, turn)).is_ok_and(|answer| answer["status"] == 0);
    (0..12).for_each(|turn| assert!(ask(0, turn), "turn {turn}"));
    for callers in CALLERS {
        print("health", callers, &level(callers, REQUESTS, Duration::ZERO, |_, _| service.health().is_ok()));
        print("events", callers, &level(callers, REQUESTS, Duration::ZERO, ask));
    }
    print("paced", PACED.0, &level(PACED.0, PACED.0 * PACED.1, PACED.2, ask));
    service.server.host.meter.times.flush();
    let table = times::printed(&service.dir.path("times.jsonl"));
    table.lines().filter(|line| ported().iter().any(|check| line.starts_with(check.name())) || line.starts_with("(")).for_each(|line| println!("{line}"));
}
