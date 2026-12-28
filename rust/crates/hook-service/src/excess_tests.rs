use hook_core::runs::Did;
use hook_core::Budget;

use super::*;

const SECOND: i64 = 1_000;
const START: i64 = 1_800_000_000_000;

fn run(hook: &'static str, ms: f64, starts: u32) -> Run {
    Run { hook, ms, starts, budget: Budget { ms: 50, starts: 0 }, did: Did::Nothing }
}

/// One Bash call by `agent` of `session` that both hooks answer; `key` is the command.
fn call(excesses: &mut Excesses, at_ms: i64, who: (&str, &str), key: u64, runs: &[Run]) -> Vec<Filing> {
    let caller = Caller { session: who.0.into(), agent: who.1.into(), tool: "Bash".into() };
    excesses.see(&Seen { at_ms: START + at_ms, event: Event::PreToolUse, caller, call_key: key, runs })
}

fn quick() -> [Run; 2] {
    [run("query-gate", 1.0, 0), run("license-guard", 1.0, 0)]
}

#[test]
fn four_busy_agents_are_no_excess() {
    let mut excesses = Excesses::default();
    // 21 calls a minute each, more than any such minute measured, some the same call five times.
    for i in 0..(4 * 21 * 10) {
        let agent = ["", "a1", "a2", "a3"][i as usize % 4];
        let filed = call(&mut excesses, i * 60 * SECOND / 84, ("s1", agent), (i / 20) as u64, &quick());
        assert_eq!(filed, [], "call {i}");
    }
    assert!(excesses.take_notices("s1").is_empty());
}

#[test]
fn one_slow_run_is_no_excess() {
    let mut excesses = Excesses::default();
    for i in 0..40 {
        let ms = if i == 20 { 30_000.0 } else { 1.0 };
        assert_eq!(call(&mut excesses, i * 5 * SECOND, ("s1", ""), i as u64, &[run("query-gate", ms, 0)]), []);
    }
    let first = &[run("license-guard", 9_000.0, 3)];
    assert_eq!(call(&mut excesses, 0, ("s1", ""), 99, first), [], "nor is the only run there was");
}

#[test]
fn a_loop_of_one_call_files_once_and_orders_its_session_once() {
    let mut excesses = Excesses::default();
    let filed: Vec<Filing> = (0..60).flat_map(|i| call(&mut excesses, i * SECOND, ("looper", "a7"), 5, &quick())).collect();
    assert_eq!(filed.len(), 1);
    let ticket = &filed[0].ticket;
    assert_eq!(ticket["shape"], "hook-excess:repeated-call:query-gate");
    let detail = ticket["detail"].as_str().unwrap();
    assert!(detail.contains("Driven by: session looper, a7, Bash") && detail.contains("license-guard: 10 runs"), "{detail}");

    assert!(excesses.take_notices("looper").is_empty(), "not before the ticket has its id");
    excesses.filed(filed[0].review, "KIT-T900", START);
    assert!(excesses.take_notices("another").is_empty());
    let notices = excesses.take_notices("looper");
    assert!(notices.len() == 1 && notices[0].contains("Filed as KIT-T900. Dispatch a review agent"), "{notices:?}");
    assert!(notices[0].contains("query-gate, license-guard") && notices[0].contains("50 more times"), "{notices:?}");
    for i in 60..120 {
        assert_eq!(call(&mut excesses, i * SECOND, ("looper", "a7"), 5, &quick()), []);
    }
    assert!(excesses.take_notices("looper").is_empty());

    // Another session in a loop on the same hooks is told of the same ticket, and of its own loop.
    assert_eq!((120..140).flat_map(|i| call(&mut excesses, i * SECOND, ("second", ""), 6, &quick())).count(), 0);
    let second = excesses.take_notices("second");
    assert!(second.len() == 1 && second[0].contains("from session second, main thread") && second[0].contains("KIT-T900"), "{second:?}");
    assert!(excesses.take_notices("second").is_empty());

    // The ticket was closed long ago and the loop is back.
    let back = 2 * EXCESS.recurs_ms;
    assert_eq!((0..20).flat_map(|i| call(&mut excesses, back + i * SECOND, ("looper", "a7"), 5, &quick())).count(), 1);
}

#[test]
fn a_hook_slow_again_and_again_is_one_ticket_and_others_join_it() {
    let mut excesses = Excesses::default();
    let slow = |hook| run(hook, 400.0, 0);
    let filed: Vec<Filing> = (0..30).flat_map(|i| call(&mut excesses, i * 10 * SECOND, ("s1", ""), i as u64, &[slow("query-gate")])).collect();
    assert_eq!(filed.len(), 1);
    assert_eq!(filed[0].ticket["shape"], "hook-excess:time:query-gate");
    assert!(filed[0].ticket["detail"].as_str().unwrap().contains("Slowest: 400 ms at 20"), "{filed:?}");
    excesses.filed(filed[0].review, "KIT-T900", START);
    assert_eq!(excesses.take_notices("s1").len(), 1);
    let mut from = |ticks: std::ops::Range<i64>, hook| ticks.flat_map(|i| call(&mut excesses, i * 10 * SECOND, ("s1", ""), i as u64, &[slow(hook)])).count();
    assert_eq!(from(30..40, "license-guard"), 0, "a second slow hook within ten minutes has the same cause: the machine");
    assert_eq!(from(100..110, "branch-guard"), 1, "much later it is another cause");
    assert_eq!(from(110..120, "license-guard"), 0, "it joins once more");
    assert_eq!(from(180..190, "license-guard"), 1, "a hook that stays slow is covered by others for a while only");
    let told = excesses.take_notices("s1");
    assert!(told.len() == 1 && told[0].contains("license-guard: at least") && !told[0].contains("query-gate"), "{told:?}");
}

#[test]
fn an_edit_hook_that_turns_ten_times_slower_is_an_excess_and_a_loaded_machine_is_none() {
    // The median of each on an edit in a release build, in ms: by `what_each_hook_costs` and in the kit's own repo.
    for (hook, ordinary) in [("holder-beat", 12.0), ("pre-write", 6.5)] {
        let check = crate::hooks::ported().into_iter().find(|check| check.name() == hook).expect("a port");
        let edit = hook_core::testing::TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit" })).build();
        let budget = check.budget_for(&edit);
        let filed = |slower: f64| {
            let mut excesses = Excesses::default();
            let run = [Run { hook, ms: ordinary * slower, starts: 0, budget, did: Did::Nothing }];
            (0..EXCESS.over_runs as i64).flat_map(|i| call(&mut excesses, i * 10 * SECOND, ("s1", ""), i as u64, &run)).count()
        };
        assert_eq!((filed(10.0), filed(5.0)), (1, 0), "{hook}: {budget:?}");
    }
}

#[test]
fn programs_started_run_after_run_are_an_excess_of_each_hook() {
    let mut excesses = Excesses::default();
    let both = [run("query-gate", 1.0, 2), run("license-guard", 1.0, 1)];
    let filed: Vec<Filing> = (0..20).flat_map(|i| call(&mut excesses, i * 10 * SECOND, ("s1", ""), i as u64, &both)).collect();
    let shapes: Vec<&Value> = filed.iter().map(|one| &one.ticket["shape"]).collect();
    assert_eq!(shapes, ["hook-excess:program-starts:query-gate", "hook-excess:program-starts:license-guard"]);
}

#[test]
fn the_run_limit_grows_with_the_live_agents() {
    // 100 different calls in one minute: too many for one agent, not for four.
    let hammer = |agents: &[&str]| {
        let mut excesses = Excesses::default();
        (0..100usize).flat_map(|i| call(&mut excesses, i as i64 * 500, ("s1", agents[i % agents.len()]), i as u64, &quick())).collect::<Vec<_>>()
    };
    let filed = hammer(&[""]);
    assert_eq!(filed.len(), 1, "both hooks of the event are one review");
    assert!(filed[0].ticket["title"].as_str().unwrap().contains("more than 70 runs in one minute, the limit for 1 live agents"), "{filed:?}");
    assert_eq!(hammer(&["", "a1", "a2", "a3"]), []);
}

#[test]
fn a_review_that_could_not_be_filed_is_still_told_and_tried_again_later() {
    let mut excesses = Excesses::default();
    let filed: Vec<Filing> = (0..10).flat_map(|i| call(&mut excesses, i * SECOND, ("s1", ""), 5, &quick())).collect();
    excesses.filed(filed[0].review, "", START);
    let told = excesses.take_notices("s1").remove(0);
    assert!(told.contains("file nothing by hand") && !told.contains("file a kit bug"), "a hand filing duplicates the kept one: {told}");
    let minute = EXCESS.joins_ms / SECOND;
    let again: Vec<i64> = (10..minute + 10).filter(|i| !call(&mut excesses, i * SECOND, ("s1", ""), 5, &quick()).is_empty()).collect();
    assert_eq!(again, [minute]);
}
