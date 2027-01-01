//! What the runner tells of each run, and the budget assertion a hook's test uses.

use std::time::Duration;

use hook_core::runs::{Did, SHARED_FACTS, WHOLE_EVENT};
use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Budget, Call, Check, Run, Runner, Verdict};
use kit_base::{exec, Env};
use serde_json::json;

struct Fake {
    name: &'static str,
    budget: Budget,
    run: fn(&Call) -> Verdict,
}

impl Check for Fake {
    fn name(&self) -> &'static str {
        self.name
    }

    fn check_id(&self) -> &'static str {
        "fake"
    }

    fn run(&self, call: &Call) -> Verdict {
        (self.run)(call)
    }

    fn budget(&self) -> Budget {
        self.budget
    }
}

/// Two programs, one of them from a helper thread.
fn starts_two(call: &Call) -> Verdict {
    std::thread::scope(|scope| {
        scope.spawn(|| exec::run_status("git", &["--version"], ".", &call.env));
    });
    exec::git(&["--version"], ".", &call.env);
    Ok(Answer::pass().context("two"))
}

fn asks_the_tree(call: &Call) -> Verdict {
    call.tree_state()?;
    Ok(Answer::pass())
}

fn agent_call(home: &TempDir) -> TestCall {
    let agent = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "Agent" });
    let mut call = TestCall::new(agent);
    for (name, value) in Env::from_process().iter() {
        call = call.env(name, value);
    }
    call.cwd(env!("CARGO_MANIFEST_DIR"))
        .env("CLAUDE_KIT_TURN_STATE", &home.path("state"))
        .env("CLAUDE_KIT_REAP_STAMP_DIR", &home.path("reap"))
        .env("CLAUDE_KIT_REGISTRY", &home.path("registry.json"))
}

/// The runs of `checks`, that of the notice which rides on the event left out.
fn runs_of(checks: [&'static dyn Check; 2]) -> Vec<Run> {
    static MAP: Fake = Fake { name: "framework-map-notice", budget: Budget::ORDINARY, run: |_| Ok(Answer::pass()) };
    let home = TempDir::new("cost");
    let answered = Runner::new([&checks[..], &[&MAP]].concat()).answer(&agent_call(&home).build()).expect("all are ported");
    assert!(answered.outcome.status == 0 && answered.failures.is_empty(), "a budget passed fails nothing");
    answered.runs.into_iter().filter(|run| run.hook != MAP.name).collect()
}

#[test]
fn each_run_tells_its_own_starts_time_and_effect() {
    static BUSY: Fake = Fake { name: "dispatch-guard", budget: Budget::ORDINARY, run: starts_two };
    static SLOW: Fake = Fake {
        name: "dispatch-label",
        budget: Budget { ms: 20, starts: 0 },
        run: |_| {
            std::thread::sleep(Duration::from_millis(40));
            Ok(Answer::pass())
        },
    };
    let runs = runs_of([&BUSY, &SLOW]);
    let told: Vec<_> = runs.iter().map(|run| (run.hook, run.starts, run.did, run.starts > run.budget.starts)).collect();
    assert_eq!(told, [("dispatch-guard", 2, Did::Warned, true), ("dispatch-label", 0, Did::Nothing, false), (WHOLE_EVENT, 2, Did::Nothing, true)]);
    assert!(runs[1].ms >= 40.0 && runs[1].is_over() && runs[2].ms >= runs[1].ms, "{runs:?}");
}

#[test]
fn two_checks_that_want_the_tree_cost_one_git() {
    static ONE: Fake = Fake { name: "dispatch-guard", budget: Budget::ORDINARY, run: asks_the_tree };
    static TWO: Fake = Fake { name: "dispatch-label", budget: Budget::ORDINARY, run: asks_the_tree };
    let runs = runs_of([&ONE, &TWO]);
    let told: Vec<_> = runs.iter().map(|run| (run.hook, run.starts)).collect();
    assert_eq!(told, [("dispatch-guard", 0), ("dispatch-label", 0), (SHARED_FACTS, 1), (WHOLE_EVENT, 1)]);
}

#[test]
fn a_hook_within_its_budget_passes_the_assertion() {
    static BUSY: Fake = Fake { name: "dispatch-guard", budget: Budget { ms: 20_000, starts: 2 }, run: starts_two };
    let home = TempDir::new("cost");
    assert_eq!(agent_call(&home).assert_within(&BUSY, BUSY.budget()).unwrap().context.as_deref(), Some("two"));
}

#[test]
#[should_panic(expected = "started 1 programs, its budget is 0")]
fn a_shared_fact_that_starts_a_program_counts_in_the_assertion() {
    static TREE: Fake = Fake { name: "dispatch-guard", budget: Budget::ORDINARY, run: asks_the_tree };
    let home = TempDir::new("cost");
    let _ = agent_call(&home).assert_within(&TREE, TREE.budget());
}

#[test]
#[should_panic(expected = "its budget is 1 ms")]
fn a_slow_hook_fails_the_assertion() {
    static SLOW: Fake = Fake {
        name: "dispatch-guard",
        budget: Budget { ms: 1, starts: 0 },
        run: |_| {
            std::thread::sleep(Duration::from_millis(5));
            Ok(Answer::pass())
        },
    };
    let home = TempDir::new("cost");
    let _ = agent_call(&home).assert_within(&SLOW, SLOW.budget());
}
