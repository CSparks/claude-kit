//! The service's own code, asked over its port: a loop leads to one ticket and one order, and what an event costs.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use common::{Service, WAIT};
use hook_service::hooks::ported;
use hook_service::times;
use serde_json::{json, Value};

#[test]
fn a_looping_subagent_leads_to_one_ticket_and_one_order_to_the_main_thread() {
    static FILED: AtomicUsize = AtomicUsize::new(0);
    static STARTS: AtomicUsize = AtomicUsize::new(0);
    let service = Service::start(|_, tickets| {
        STARTS.fetch_add(1, Ordering::SeqCst);
        FILED.fetch_add(tickets.len(), Ordering::SeqCst);
        tickets.iter().map(|_| "KIT-T900".to_string()).collect()
    });
    for _ in 0..25 {
        let answer = service.ask("PreToolUse", "a1", "ls src");
        assert_eq!((&answer["status"], answer["stdout"].as_str()), (&json!(0), Some("")), "a loop is never stopped, nor its subagent told: {}", answer["stderr"]);
    }
    let started = Instant::now();
    let told = loop {
        let answer = service.ask("PostToolUse", "", &format!("ls {:?}", started.elapsed()));
        if answer["stdout"] != "" {
            break answer;
        }
        assert!(started.elapsed() < WAIT, "nothing was told");
    };
    let document: Value = serde_json::from_str(told["stdout"].as_str().unwrap()).unwrap();
    let context = document["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert!(context.contains("Filed as KIT-T900. Dispatch a review agent") && context.contains("session s1, a1, Bash"), "{context}");
    assert_eq!(service.ask("PostToolUse", "", "ls again")["stdout"], "", "once");
    assert_eq!((FILED.load(Ordering::SeqCst), STARTS.load(Ordering::SeqCst)), (1, 1));
}

/// Prints the ported hooks and the whole event; a hook with no port is a stand-in, whose time is the core's alone. The
/// numbers of a loaded machine are no result.
#[test]
#[ignore = "a measurement: run alone, by name, with --release"]
fn what_a_bash_call_costs() {
    let service = Service::start(|_, tickets| tickets.iter().map(|_| String::new()).collect());
    let mut waited = [Vec::new(), Vec::new()];
    for i in 0..50 {
        for (event, waited) in ["PreToolUse", "PostToolUse"].into_iter().zip(&mut waited) {
            let started = Instant::now();
            let answer = service.ask(event, "", &format!("cd src && cargo check -p crate-{i} 2>&1 | tail -5"));
            waited.push(started.elapsed().as_secs_f64() * 1e3);
            assert_eq!(answer["status"], 0, "{answer}");
        }
    }
    for (event, mut waited) in ["PreToolUse", "PostToolUse"].into_iter().zip(waited) {
        waited.sort_by(f64::total_cmp);
        println!("{event} Bash, request to answer: median {:.2} ms, p90 {:.2} ms, max {:.2} ms", waited[24], waited[44], waited[49]);
    }
    service.server.host.meter.times.flush();
    let table = times::printed(&service.dir.path("times.jsonl"));
    let real = |line: &&str| ported().iter().any(|check| line.starts_with(check.name())) || line.starts_with(['h', '(']) && !line.starts_with("hand-");
    table.lines().filter(real).for_each(|line| println!("{line}"));
    let refused = service.ask("PreToolUse", "", "cd src && grep -rn needle .");
    assert_eq!(refused["status"], 2, "the gates judged here: {refused}");
}
