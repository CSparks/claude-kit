//! One event through the runner, with stand-in checks under the names of wired hooks.

use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use hook_core::run::NotAnswered;
use hook_core::runs::{Failure, FailureCause};
use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Call, Check, Event, Outcome, Runner, Verdict};
use kit_background_facts::{Kind, SHARED};
use kit_store::cache::testing::hydrated;
use kit_store::cache::{db_path, open_counts, pending};
use serde_json::{json, Value};

/// A check of any name that does what its function says.
struct Fake {
    name: &'static str,
    run: fn(&Call) -> Verdict,
    refused: fn(),
}

impl Check for Fake {
    fn name(&self) -> &'static str {
        self.name
    }

    fn check_id(&self) -> &'static str {
        "whole-hook"
    }

    fn run(&self, call: &Call) -> Verdict {
        (self.run)(call)
    }

    fn call_refused(&self, _call: &Call) {
        (self.refused)()
    }
}

const fn fake(name: &'static str, run: fn(&Call) -> Verdict) -> Fake {
    Fake { name, run, refused: || {} }
}

/// Rides on nearly every event.
static MAP: Fake = fake("framework-map-notice", |_| Ok(Answer::pass()));

fn runner(checks: &[&'static dyn Check]) -> Runner {
    Runner::new(checks.to_vec())
}

struct Home {
    dir: TempDir,
    failures: Mutex<Vec<Failure>>,
}

impl Home {
    fn new() -> Home {
        Home { dir: TempDir::new("run"), failures: Mutex::default() }
    }

    fn call(&self, payload: Value) -> TestCall {
        TestCall::new(payload)
            .cwd(&self.dir.path("repo"))
            .env("CLAUDE_KIT_TURN_STATE", &self.dir.path("state"))
            .env("CLAUDE_KIT_REAP_STAMP_DIR", &self.dir.path("reap"))
            .env("CLAUDE_HOME", &self.dir.path("home"))
            .env("CLAUDE_KIT_REGISTRY", &self.dir.path("registry.json"))
            .env("HOME", &self.dir.path("home"))
            .env("USERPROFILE", &self.dir.path("home"))
    }

    fn answer(&self, runner: &Runner, call: TestCall) -> Result<Outcome, NotAnswered> {
        let answered = runner.answer(&call.build())?;
        self.failures.lock().unwrap().extend(answered.failures);
        Ok(answered.outcome)
    }

    fn failed(&self) -> Vec<(&'static str, FailureCause, String)> {
        self.failures.lock().unwrap().iter().map(|one| (one.hook, one.cause, one.detail.clone())).collect()
    }
}

fn workflow() -> Value {
    json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "Workflow", "tool_input": { "script": "x" } })
}

fn agent_start() -> Value {
    json!({ "hook_event_name": "SubagentStart", "session_id": "s1", "agent_id": "a1" })
}

#[test]
fn an_event_with_a_hook_or_a_rider_that_has_no_port_is_not_answered() {
    static CREW: Fake = fake("broken-crate-notice", |_| panic!("nothing of the event may run"));
    let home = Home::new();
    let read = json!({ "hook_event_name": "PostToolUse", "session_id": "s1", "tool_name": "Read" });
    let without = vec!["asked-capture", "gates-off-notice", "design-rulings-notice", "framework-map-notice", "quiet-agent-notice", "kept-message", "agent-size-notice"];
    assert_eq!(home.answer(&runner(&[&CREW]), home.call(read)), Err(NotAnswered::Unported(without)));
    assert_eq!(home.answer(&runner(&[]), home.call(workflow())), Err(NotAnswered::Unported(vec!["workflow-gate"])));
    assert!(!fs::exists(home.dir.path("state")).unwrap(), "no marker");
}

/// Every check before a Write but the ones a test puts in, each of which would open the path.
fn wired_for(event: &'static str, tool: &'static str) -> Runner {
    let opens = |_: &Call| -> Verdict { panic!("a check of a path nothing may open") };
    let event = Event::parse(event).expect("an event");
    let names = Runner::new(Vec::new()).unported(event, tool);
    Runner::new(names.into_iter().map(|name| &*Box::leak(Box::new(fake(name, opens))) as &'static dyn Check).collect())
}

#[test]
fn no_check_sees_a_file_tools_path_off_the_local_drives() {
    let home = Home::new();
    let odd = if cfg!(windows) { ["D:/a/x.rs.", "D:/a/b /x.rs", "D:/a/x.rs:y", "D:/a/nul"].as_slice() } else { &[] };
    for path in ["//host/share/x.rs", r"\??\UNC\host\share\x.rs"].iter().filter(|path| cfg!(windows) || path.starts_with('/')).chain(odd) {
        for (tool, field) in [("Write", "file_path"), ("Edit", "file_path"), ("NotebookEdit", "notebook_path"), ("Read", "file_path"), ("Grep", "path"), ("Glob", "path"), ("Glob", "pattern")] {
            let payload = |event: &str| json!({ "hook_event_name": event, "session_id": "s1", "tool_name": tool, "tool_input": { field: path } });
            let before = home.answer(&wired_for("PreToolUse", tool), home.call(payload("PreToolUse"))).unwrap();
            assert!(before.status == 2 && before.stderr.contains("check-id local-path") && before.stderr.contains(path), "{tool} {path}: {before:?}");
            let after = home.answer(&wired_for("PostToolUse", tool), home.call(payload("PostToolUse"))).unwrap();
            assert_eq!(after, Outcome::default(), "{tool} {path}");
        }
    }
    assert_eq!(home.failed(), []);
}

#[test]
fn the_parts_a_check_times_come_back_with_the_answer() {
    static GATE: Fake = fake("workflow-gate", |call| {
        call.env.timed("walk", || ());
        call.env.timed("walk", || ());
        Ok(Answer::pass())
    });
    let home = Home::new();
    let answered = runner(&[&GATE]).answer(&home.call(workflow()).build()).unwrap();
    let names: Vec<&str> = answered.parts.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, ["walk"], "one part, the two times added");
}

#[test]
fn the_main_thread_hears_once_what_was_found_since_its_start() {
    const FACT: Kind = Kind { name: "run-test", stale_after_ms: 1_000, limit_ms: 1_000 };
    static GATE: Fake = fake("workflow-gate", |_| Ok(Answer::pass()));
    static STARTED: Fake = fake("agent-roster", |_| Ok(Answer::pass()));
    let home = Home::new();
    // Tests beside this one ask for the news of session s1.
    let workflow = || {
        let mut call = workflow();
        call["session_id"] = json!("s-news");
        call
    };
    let env = home.call(workflow()).build().env;
    SHARED.follow(["s-news", "/repo"], &FACT, &env, 0, None, |known| vec![format!("repo: {}", known.value)]);
    let ask = |payload: Value| home.answer(&runner(&[&GATE, &STARTED]), home.call(payload).now_ms(0)).unwrap();
    assert_eq!(ask(workflow()), Outcome::default(), "nothing is known yet, and nothing waits");
    SHARED.ask(&FACT, "/repo", &env, 0, |_| Some("two new commits".into()));
    let until = Instant::now() + Duration::from_secs(10);
    while SHARED.ask(&FACT, "/repo", &env, 0, |_| None).is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut of_an_agent = workflow();
    of_an_agent["agent_id"] = json!("a1");
    assert_eq!(ask(of_an_agent), Outcome::default(), "a subagent was not told the start");
    let said: Value = serde_json::from_str(&ask(workflow()).stdout).expect("a document");
    let context = said["hookSpecificOutput"]["additionalContext"].as_str().expect("context");
    assert!(context.starts_with("CHECKED SINCE THIS SESSION STARTED") && context.ends_with("\n  repo: two new commits"), "{context}");
    assert_eq!(ask(workflow()), Outcome::default(), "once");
}

/// No other test here asks the database, so the change that waits holds up none of them.
#[test]
fn a_check_that_judged_by_old_rows_says_so_once_an_hour() {
    static GATE: Fake = fake("workflow-gate", |call| {
        open_counts(&call.env).map(|_| Answer::pass()).or_else(|why| Ok(Answer::pass().note(&why.to_string())))
    });
    let home = Home::new();
    fs::create_dir_all(home.dir.path("repo")).unwrap();
    home.dir.write("repo/.ai/tickets/ZZ-T1-a.md", "---\nid: ZZ-T1\nstatus: todo\n---\n");
    let env = hydrated(&home.dir.path("repo"));
    let ask = |now: i64| home.answer(&runner(&[&GATE]), home.call(workflow()).env("CLAUDE_KIT_DB", &db_path(&env)).now_ms(now)).unwrap();
    assert_eq!(ask(0), Outcome::default());
    pending::noticed(1);
    let said = ask(0);
    assert!(said.status == 0 && said.stdout.contains("additionalContext") && said.stdout.contains("had not read the newest changes"), "{said:?}");
    assert_eq!(ask(1), Outcome::default());
    assert!(ask(3_600_000).stdout.contains("had not read the newest changes"));
    pending::done(1);
    assert_eq!(ask(7_200_000), Outcome::default());
}

#[test]
fn an_event_no_hook_is_wired_to_passes() {
    let home = Home::new();
    let read = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "WebFetch" });
    assert_eq!(home.answer(&runner(&[]), home.call(read)), Ok(Outcome::default()));
}

#[test]
fn a_refusal_is_recorded_and_the_event_is_marked_as_run() {
    static FORGOT: AtomicUsize = AtomicUsize::new(0);
    static GATE: Fake = Fake {
        name: "workflow-gate",
        run: |_| Ok(Answer::refuse("\nBLOCKED: no label.\n(id: workflow-labels)\n")),
        refused: || {
            FORGOT.fetch_add(1, Ordering::SeqCst);
        },
    };
    let home = Home::new();
    let outcome = home.answer(&runner(&[&GATE]), home.call(workflow())).unwrap();
    assert_eq!((outcome.status, outcome.stderr.as_str()), (2, "\nBLOCKED: no label.\n(id: workflow-labels)\n"));
    let record: Value = serde_json::from_str(&fs::read_to_string(home.dir.path("reap/gate-strictness.jsonl")).unwrap()).unwrap();
    assert_eq!((&record["check"], &record["line"], &record["project"]), (&json!("workflow-labels"), &json!("BLOCKED: no label."), &json!("repo")));
    assert!(fs::exists(home.dir.path("state/gate-heartbeats/s1/run.PreToolUse.workflow-gate.mjs")).unwrap());
    assert_eq!(FORGOT.load(Ordering::SeqCst), 1);
    assert!(home.failed().is_empty());
}

#[test]
fn a_check_that_fails_is_skipped_told_and_left_for_filing() {
    static GATE: Fake = fake("workflow-gate", |_| Err("no such table".into()));
    let home = Home::new();
    let outcome = home.answer(&runner(&[&GATE]), home.call(workflow())).unwrap();
    assert_eq!(outcome.status, 0);
    let told: Value = serde_json::from_str(&outcome.stdout).unwrap();
    assert_eq!(
        told["hookSpecificOutput"]["additionalContext"],
        "KIT FAULT (workflow-gate): the whole-hook check threw and was SKIPPED, so this call was not judged by it: Error: no such table. \
         Filed in the kit store as gate-check-error:workflow-gate:whole-hook; report it to the coordinator."
    );
    assert_eq!(home.failed(), [("workflow-gate", FailureCause::Fault, "no such table".to_string())]);
}

#[test]
fn a_panic_costs_only_the_check_that_panicked() {
    static LOST: Fake = fake("dispatch-guard", |call| panic!("lost {}", call.payload.tool_name()));
    static KEPT: Fake = fake("dispatch-label", |_| Ok(Answer::refuse("the label is missing")));
    let home = Home::new();
    let agent = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "Agent" });
    let outcome = home.answer(&runner(&[&LOST, &KEPT, &MAP]), home.call(agent)).unwrap();
    assert_eq!((outcome.status, outcome.stderr.as_str()), (2, "the label is missing"));
    assert_eq!(home.failed(), [("dispatch-guard", FailureCause::Crash, "lost Agent".to_string())]);
}

/// Panics, and settles its call as a check past its limit does.
struct Settles;

impl Check for Settles {
    fn name(&self) -> &'static str {
        "dispatch-guard"
    }

    fn check_id(&self) -> &'static str {
        "settles"
    }

    fn run(&self, _call: &Call) -> Verdict {
        panic!("lost")
    }

    fn at_limit(&self, call: &Call) -> Answer {
        Answer::refuse(format!("{} was not judged", call.payload.tool_name()))
    }
}

#[test]
fn a_check_that_panicked_settles_its_call_as_one_past_its_limit_does() {
    static KEPT: Fake = fake("dispatch-label", |_| Ok(Answer::pass()));
    let home = Home::new();
    let agent = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "Agent" });
    let outcome = home.answer(&runner(&[&Settles, &KEPT, &MAP]), home.call(agent)).unwrap();
    assert_eq!((outcome.status, outcome.stderr.as_str()), (2, "Agent was not judged"));
}

/// A runner in which `one` does its work and every other hook and rider of the event passes.
fn runner_of_all(event: Event, tool: &str, one: &'static dyn Check) -> Runner {
    let mut checks = vec![one];
    for hook in Runner::new(checks.clone()).unported(event, tool) {
        if !checks.iter().any(|check| check.name() == hook) {
            checks.push(Box::leak(Box::new(fake(hook, |_| Ok(Answer::pass())))));
        }
    }
    Runner::new(checks)
}

#[test]
fn a_check_that_must_fail_closed_refuses_when_it_panics_or_passes_its_limit() {
    static PANICS: Fake = fake("hand-write-detect", |_| panic!("no snapshot"));
    static STUCK: Fake = fake("hand-write-detect", |call| {
        std::thread::sleep(call.time_left() + Duration::from_millis(100));
        Ok(Answer::pass())
    });
    let passed = "hand-write-detect.mjs passed its 200 ms limit";
    for (check, cause, detail) in [(&PANICS, FailureCause::Crash, "no snapshot"), (&STUCK, FailureCause::TimeLimit, passed)] {
        let home = Home::new();
        let shell = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "Bash", "tool_input": { "command": "ls" } });
        let runner = runner_of_all(Event::PreToolUse, "Bash", check);
        let outcome = home.answer(&runner, home.call(shell).env("CLAUDE_KIT_HOOK_LIMIT_MS", "200")).unwrap();
        assert_eq!(outcome.status, 2, "{outcome:?}");
        assert!(outcome.stderr.contains("BLOCKED") && !outcome.stderr.contains("failing open"), "{outcome:?}");
        assert_eq!(home.failed(), [("hand-write-detect", cause, detail.to_string())]);
    }
}

#[test]
fn a_stuck_check_is_left_behind_and_the_others_still_answer() {
    static STUCK: Fake = fake("dispatch-guard", |call| {
        while !call.time_is_up() {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(400));
        Ok(Answer::refuse("too late to count"))
    });
    static KEPT: Fake = fake("dispatch-label", |_| Ok(Answer::pass().context("row label added")));
    let home = Home::new();
    let agent = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "Agent" });
    let runner = runner(&[&STUCK, &KEPT, &MAP]);
    let started = Instant::now();
    let outcome = home.answer(&runner, home.call(agent).env("CLAUDE_KIT_HOOK_LIMIT_MS", "200")).unwrap();
    assert_eq!(outcome.status, 0);
    assert!(outcome.stdout.contains("row label added"));
    assert!(outcome.stderr.contains("dispatch-guard.mjs passed its 200 ms limit") && outcome.stderr.contains("failing open"), "{outcome:?}");
    assert_eq!(runner.abandoned(), 1);
    assert_eq!(home.failed(), [("dispatch-guard", FailureCause::TimeLimit, "dispatch-guard.mjs passed its 200 ms limit".to_string())]);
    while runner.abandoned() > 0 {
        assert!(started.elapsed() < Duration::from_secs(20), "the stuck check never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn events_use_the_threads_of_those_before_them() {
    static PASSES: Fake = fake("query-gate", |_| Ok(Answer::pass()));
    const EVENTS: u64 = 40;
    let home = Home::new();
    let runner = runner_of_all(Event::PreToolUse, "Bash", &PASSES);
    let shell = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "tool_name": "Bash", "tool_input": { "command": "ls" } });
    let hooks = hook_core::wiring::hooks_for(Event::PreToolUse, "Bash").len() as u64;
    for _ in 0..EVENTS {
        assert_eq!(home.answer(&runner, home.call(shell.clone())).unwrap(), Outcome::default());
    }
    assert!(runner.threads_started() <= 4 * hooks, "{} threads for {EVENTS} events of {hooks} hooks", runner.threads_started());
}

#[test]
fn a_subagents_second_refusal_of_a_habit_opens_with_what_to_do_instead() {
    static GATE: Fake = fake("workflow-gate", |_| Ok(Answer::refuse("BLOCKED (id: store-grep)")));
    let home = Home::new();
    let mut payload = workflow();
    payload["agent_id"] = json!("a1");
    let gate = runner(&[&GATE]);
    let first = home.answer(&gate, home.call(payload.clone())).unwrap();
    let second = home.answer(&gate, home.call(payload)).unwrap();
    assert_eq!(first.stderr, "BLOCKED (id: store-grep)");
    assert_eq!(second.stderr, "A .ai/ item: q show <id> [<id> ...].\nBLOCKED (id: store-grep)");
}

#[test]
fn nothing_runs_in_an_excluded_tree() {
    static GATE: Fake = fake("workflow-gate", |_| Ok(Answer::refuse("no")));
    let home = Home::new();
    home.dir.write("registry.json", &json!({ "excluded": [home.dir.path("repo")] }).to_string());
    assert_eq!(home.answer(&runner(&[&GATE]), home.call(workflow())), Ok(Outcome::default()));
}

/// The file keeps its time and size, so only what was kept of it could answer the second event.
#[test]
fn a_registry_that_could_not_be_read_is_read_again_at_the_next_event() {
    static GATE: Fake = fake("workflow-gate", |_| Ok(Answer::refuse("no")));
    let home = Home::new();
    let gate = runner(&[&GATE]);
    let whole = json!({ "excluded": [home.dir.path("repo")] }).to_string();
    let an_hour_ago = std::time::SystemTime::now() - Duration::from_secs(60 * 60);
    let put = |text: &str| {
        home.dir.write("registry.json", text);
        fs::File::options().write(true).open(home.dir.path("registry.json")).unwrap().set_modified(an_hour_ago).unwrap();
    };
    put(&"{".repeat(whole.len()));
    assert!(home.answer(&gate, home.call(workflow())).unwrap().stderr.contains("no"), "the checks run meanwhile");
    put(&whole);
    assert_eq!(home.answer(&gate, home.call(workflow())), Ok(Outcome::default()));
}

#[test]
fn a_rider_runs_after_its_carrier() {
    static ORDER: Mutex<Vec<&str>> = Mutex::new(Vec::new());
    static CARRIER: Fake = fake("broken-crate-notice", |_| {
        std::thread::sleep(Duration::from_millis(30));
        ORDER.lock().unwrap().push("carrier");
        Ok(Answer::pass())
    });
    static ASKED: Fake = fake("asked-capture", |_| {
        ORDER.lock().unwrap().push("asked");
        Ok(Answer::pass().context("a question was recorded"))
    });
    static BESIDE: Fake = fake("gates-off-notice", |_| Ok(Answer::pass()));
    static LAST: Fake = fake("design-rulings-notice", |_| Ok(Answer::pass()));
    static QUIET: Fake = fake("quiet-agent-notice", |_| Ok(Answer::pass()));
    static KEPT: Fake = fake("kept-message", |_| Ok(Answer::pass()));
    static SIZE: Fake = fake("agent-size-notice", |_| Ok(Answer::pass()));
    let home = Home::new();
    let read = json!({ "hook_event_name": "PostToolUse", "session_id": "s1", "tool_name": "Read" });
    let all = runner(&[&CARRIER, &ASKED, &BESIDE, &LAST, &MAP, &QUIET, &KEPT, &SIZE]);
    assert!(home.answer(&all, home.call(read)).unwrap().stdout.contains("a question was recorded"));
    assert_eq!(*ORDER.lock().unwrap(), ["carrier", "asked"]);
}

#[test]
fn a_slow_event_names_the_programs_it_started_and_a_quick_one_none() {
    static GUIDE: Fake = fake("subagent-gate-guide", |call| {
        assert!(kit_base::exec::git_try(&["--version"], &call.env.get("HOME").unwrap_or("."), &call.env).ok);
        if call.agent() == "slow" {
            std::thread::sleep(Duration::from_millis(1_100));
        }
        Ok(Answer::pass())
    });
    let home = Home::new();
    fs::create_dir_all(home.dir.path("home")).unwrap();
    let named = |agent: &str| {
        let mut payload = agent_start();
        payload["agent_id"] = json!(agent);
        let answered = runner(&[&GUIDE]).answer(&home.call(payload).build()).unwrap();
        let whole = answered.runs.last().expect("the whole event").ms;
        (answered.programs, whole)
    };
    let (slow, _) = named("slow");
    assert!(slow.len() == 1 && slow[0].ends_with(" ms: git --version"), "{slow:?}");
    // A loaded machine may make the quick event a slow one.
    let (quick, ms) = named("a1");
    assert!(quick.is_empty() || ms >= 1_000.0, "{quick:?} in {ms} ms");
}

#[test]
fn a_check_sees_no_lock_taking_git_and_its_own_limit() {
    static GUIDE: Fake = fake("subagent-gate-guide", |call| {
        assert_eq!(call.env.get("GIT_OPTIONAL_LOCKS"), Some("0"));
        assert!(call.time_left() <= Duration::from_millis(9000) && !call.time_is_up());
        Ok(Answer::pass().context(call.agent()))
    });
    let home = Home::new();
    let outcome = home.answer(&runner(&[&GUIDE]), home.call(agent_start()).env("CLAUDE_KIT_HOOK_LIMIT_MS", "9000")).unwrap();
    assert_eq!(outcome.stdout, r#"{"hookSpecificOutput":{"hookEventName":"SubagentStart","additionalContext":"a1"}}"#);
}
