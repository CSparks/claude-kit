//! Runs that never come back. One test: the line belongs to the whole process. It starts no program.

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use kit_background_facts::line::AT_ONCE;
use kit_background_facts::{ask, Kind};
use kit_base::Env;

const STUCK: Kind = Kind { name: "stuck", stale_after_ms: 1_000_000, limit_ms: 100 };
const QUICK: Kind = Kind { name: "quick", stale_after_ms: 1_000_000, limit_ms: 1_000 };
const NOW: i64 = 1_000_000;
const PATIENCE: Duration = Duration::from_secs(40);

fn wait_for(what: &str, is_so: impl Fn() -> bool) {
    let until = Instant::now() + PATIENCE;
    while !is_so() {
        assert!(Instant::now() < until, "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_run_that_never_ends_gives_its_turn_back_and_is_heard_when_it_ends_after_all() {
    let state = std::env::temp_dir().join(format!("kit-facts-stuck-{}", std::process::id()));
    std::fs::create_dir_all(&state).expect("a folder");
    let env = Env::from_pairs([("CLAUDE_KIT_TURN_STATE", state.to_string_lossy().as_ref())]);
    // Held here until the runs may end.
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().expect("free");
    for at in 0..AT_ONCE {
        let gate = Arc::clone(&gate);
        ask(&STUCK, &format!("/stuck-{at}"), &env, NOW, move |_| {
            drop(gate.lock().unwrap_or_else(PoisonError::into_inner));
            Some("late".into())
        });
    }
    let (running, most, asked) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), AtomicUsize::new(0));
    let quick = || {
        let (running, most) = (Arc::clone(&running), Arc::clone(&most));
        ask(&QUICK, &format!("/quick-{}", asked.fetch_add(1, SeqCst)), &env, NOW, move |_| {
            most.fetch_max(running.fetch_add(1, SeqCst) + 1, SeqCst);
            std::thread::sleep(Duration::from_millis(20));
            running.fetch_sub(1, SeqCst);
            Some("done".into())
        });
    };
    // Each new fact is put in line, which is when a run past its limit is found.
    wait_for("a turn", || {
        quick();
        ask(&QUICK, "/quick-0", &env, NOW, |_| None).is_some()
    });
    drop(held);
    wait_for("the late answers", || (0..AT_ONCE).all(|at| ask(&STUCK, &format!("/stuck-{at}"), &env, NOW, |_| None).is_some()));
    (0..10).for_each(|_| quick());
    let last = asked.load(SeqCst) - 1;
    wait_for("the line to end", || ask(&QUICK, &format!("/quick-{last}"), &env, NOW, |_| None).is_some());
    assert!(most.load(SeqCst) <= AT_ONCE, "{} at once", most.load(SeqCst));
    let _ = std::fs::remove_dir_all(&state);
}
