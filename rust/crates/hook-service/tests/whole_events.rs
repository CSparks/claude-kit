//! The ordinary event of each kind through every hook wired to it, in an adopted repo with a database.

use std::path::Path;
use std::process::Command;
use std::time::SystemTime;

use hook_core::run::Runner;
use hook_core::runs::WHOLE_EVENT;
use hook_core::testing::TestCall;
use hook_core::{Call, Check, Event, Verdict};
use hook_parity::{kit_root, Side};
use hook_service::hooks::ported;
use kit_base::iso_time::iso_string;
use kit_base::Clock;
use serde_json::{json, Value};

const CONFIG: &str = "ids:\n  key: \"KIT\"\nquiet_hours: off\n";
const TAGS: &str = "[job: build] [difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m] [prior-work-checked: none]";

fn now_ms() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as i64
}

/// A machine of its own: nothing here reads or changes the real home, and no sweep for left-over processes is due.
fn world() -> Side {
    let mut side = Side::new("whole");
    let day = &iso_string(now_ms())[..10];
    // A web server that runs, so that none is started.
    side.write("home/.claude/claude-kit-web/server.json", &json!({ "pid": std::process::id(), "port": 1 }).to_string());
    side.write("home/.claude/claude-kit-web/kit-repo-told", "");
    side.write("repo/.ai/config.yml", CONFIG);
    side.write("repo/.ai/tickets/KIT-T9002-laps.md", "---\nid: KIT-T9002\ntype: bug\ntitle: The lap counter skips\nstatus: doing\n---\n");
    side.write("repo/src/a.rs", "two\n");
    let table = format!("dispatch:\n  refresh_days: 7\n  jobs:\n    build:\n      family: sonnet\n      effort: high\n      evidence: {day}\n      use: \"code\"\n  aliases:\n    sonnet: claude-sonnet-5-6\n");
    side.write("ladder/.ai/config.yml", &table);
    side.write("ladder/.ai/model-lineup.json", &format!("{{\"refreshed\":\"{day}\",\"models\":[]}}\n"));
    let rows = [
        json!({ "type": "user", "timestamp": iso_string(now_ms()), "message": { "content": "Fix the lap counter." } }),
        json!({ "type": "assistant", "timestamp": iso_string(now_ms()), "message": { "content": [{ "type": "text", "text": "The lap counter starts at zero." }] } }),
    ];
    side.write("t.jsonl", &rows.iter().map(|row| format!("{row}\n")).collect::<String>());
    let ladder = format!("{}/ladder", side.dir);
    side.env.set("CLAUDE_KIT_LADDER_ROOT", &ladder);
    side.env.set("CLAUDE_KIT_BUILD_SLOT_DIR", &format!("{}/slots", side.dir));
    let hydrate = format!("{}/scripts/hydrate-db.mjs", kit_root());
    let filled = Command::new("node").args([&hydrate, "--root", &side.repo, "--db", side.env.get("CLAUDE_KIT_DB").unwrap()]).output().expect("node");
    assert!(filled.status.success(), "{}", String::from_utf8_lossy(&filled.stderr));
    side.git(&["config", "core.autocrlf", "false"]);
    side.git(&["add", "-A"]);
    // Before the turn: a stop after a commit of its own turn asks git what landed.
    side.env.set("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z");
    side.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "init"]);
    side.env.remove("GIT_COMMITTER_DATE");
    let stamp = kit_store::questions::reap_state::reap_stamp_path(&side.env).unwrap();
    std::fs::write(Path::new(&stamp), now_ms().to_string()).unwrap();
    side
}

fn event(side: &Side, name: &str, more: Value) -> Value {
    let mut payload = json!({ "hook_event_name": name, "session_id": "s1", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) });
    payload.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    payload
}

fn events(side: &Side) -> Vec<Value> {
    let tool = |name: &str, tool: &str, input: Value| event(side, name, json!({ "tool_name": tool, "tool_input": input, "tool_use_id": "t1" }));
    let bash = || json!({ "command": "cd src && git log -3 --oneline" });
    let file = format!("{}/src/a.rs", side.repo);
    let edit = || json!({ "file_path": file, "old_string": "one", "new_string": "two" });
    let agent = || json!({ "subagent_type": "claude-kit:implementer", "description": "[Sonnet 5.6] laps", "model": "sonnet",
        "prompt": format!("{TAGS} [paths: src/laps.rs] fix KIT-T9002, the lap counter. Leave it compiling.") });
    let send = || json!({ "to": "a1", "message": "go on" });
    let question = || json!({ "questions": [{ "header": "Loader", "question": "How should the loader read its files at start?", "options": [
        { "label": "(Recommended) Read once", "description": "Chris gets a faster start, for example 2 seconds off." },
        { "label": "Read twice", "description": "Chris keeps the start of 4 seconds, for example on the big map." }] }] });
    vec![
        tool("PreToolUse", "Bash", bash()),
        tool("PreToolUse", "Edit", edit()),
        tool("PreToolUse", "Read", json!({ "file_path": file })),
        tool("PreToolUse", "Grep", json!({ "pattern": "two", "path": file })),
        tool("PreToolUse", "AskUserQuestion", question()),
        tool("PreToolUse", "ExitPlanMode", json!({ "plan": "Fix the lap counter." })),
        tool("PreToolUse", "Agent", agent()),
        tool("PreToolUse", "Workflow", json!({ "script": "return 1;" })),
        tool("PreToolUse", "SendMessage", send()),
        event(side, "PreToolUse", json!({ "tool_name": "SubagentHandback", "tool_input": { "message": "done" }, "tool_use_id": "t1", "agent_id": "a1" })),
        tool("PostToolUse", "Bash", bash()),
        tool("PostToolUse", "Edit", edit()),
        tool("PostToolUse", "Read", json!({ "file_path": file })),
        tool("PostToolUse", "Agent", agent()),
        tool("PostToolUse", "SendMessage", send()),
        tool("PostToolUse", "TaskStop", json!({ "task_id": "a1" })),
        tool("PostToolUse", "AskUserQuestion", question()),
        tool("PostToolUse", "mcp__context7__query-docs", json!({ "libraryName": "serde", "query": "derive" })),
        tool("PostToolUseFailure", "Bash", bash()),
        tool("PostToolUseFailure", "Edit", edit()),
        event(side, "UserPromptSubmit", json!({ "prompt": "Fix the lap counter." })),
        event(side, "SessionStart", json!({ "source": "startup" })),
        event(side, "SessionStart", json!({ "source": "compact" })),
        event(side, "PreCompact", json!({ "trigger": "manual" })),
        event(side, "SubagentStart", json!({ "agent_id": "a1", "agent_type": "implementer" })),
        event(side, "SubagentStop", json!({ "agent_id": "a1", "agent_transcript_path": format!("{}/t.jsonl", side.dir) })),
        event(side, "Stop", json!({})),
    ]
}

fn call(side: &Side, payload: &Value) -> Call {
    let mut call = side.env.iter().fold(TestCall::new(payload.clone()).cwd(&side.repo).kit_root(&kit_root()), |call, (name, value)| call.env(name, value)).build();
    call.clock = Clock::system();
    call
}

fn label(payload: &Value) -> String {
    let text = |key: &str| payload.get(key).and_then(Value::as_str).unwrap_or("");
    format!("{} {}{}", text("hook_event_name"), text("tool_name"), text("source"))
}

/// A questionnaire passes only once `q gates question` has kept its summary.
fn refused(payload: &Value) -> bool {
    payload["hook_event_name"] == "PreToolUse" && payload["tool_name"] == "AskUserQuestion"
}

/// The hooks and riders that run on this event.
fn wired(payload: &Value) -> Vec<&'static str> {
    let event = Event::parse(payload["hook_event_name"].as_str().unwrap()).unwrap();
    let subject = payload.get("tool_name").or(payload.get("source")).and_then(Value::as_str).unwrap_or("");
    Runner::new(Vec::new()).unported(event, subject)
}

struct Panics(&'static str);

impl Check for Panics {
    fn name(&self) -> &'static str {
        self.0
    }

    fn check_id(&self) -> &'static str {
        "panics"
    }

    fn run(&self, _call: &Call) -> Verdict {
        panic!("a check that panics")
    }
}

/// `first`, then every port; the first of a name runs.
fn runner_with(first: Option<&'static dyn Check>) -> Runner {
    Runner::new(first.into_iter().chain(ported()).collect())
}

#[test]
fn every_wired_hook_has_a_port() {
    let side = world();
    let ports: Vec<&str> = ported().iter().map(|check| check.name()).collect();
    let missing: Vec<&str> = events(&side).iter().flat_map(wired).filter(|hook| !ports.contains(hook)).collect();
    assert!(missing.is_empty(), "no port of {missing:?}");
    let seen: Vec<&str> = events(&side).iter().flat_map(wired).collect();
    let unseen: Vec<&&str> = ports.iter().filter(|port| !seen.contains(port)).collect();
    assert!(unseen.is_empty(), "no event here reaches {unseen:?}");
}

#[test]
fn every_port_stays_within_its_budget_on_each_of_its_ordinary_events() {
    let side = world();
    let mut wrong = Vec::new();
    for payload in events(&side) {
        let hooks = wired(&payload);
        for check in ported().into_iter().filter(|check| hooks.contains(&check.name())) {
            let call = call(&side, &payload);
            let budget = check.budget_for(&call);
            let run = || {
                // The first event after a commit asks git for what the later ones read from its record.
                let _ = check.run(&call);
                TestCall::from(call).assert_within(check, budget)
            };
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
                Ok(Ok(answer)) if !answer.is_refusal() || refused(&payload) => {}
                Ok(said) => wrong.push(format!("{}: {}: {said:?}", label(&payload), check.name())),
                Err(why) => wrong.push(format!("{}: {}", label(&payload), why.downcast_ref::<String>().cloned().unwrap_or_default())),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore = "a measurement: run alone, by name, with --release"]
fn what_each_hook_costs() {
    const RUNS: usize = 11;
    let side = world();
    println!("hook | event | median ms | longest ms | programs | budget");
    for payload in events(&side) {
        let hooks = wired(&payload);
        for check in ported().into_iter().filter(|check| hooks.contains(&check.name())) {
            let mut times = Vec::new();
            let mut starts = 0;
            for _ in 0..RUNS {
                let mut call = call(&side, &payload);
                call.env = call.env.for_event();
                let started = std::time::Instant::now();
                let _ = check.run(&call);
                times.push(started.elapsed().as_secs_f64() * 1e3);
                starts = call.env.starts() + call.env.shared_starts();
            }
            times.sort_by(f64::total_cmp);
            let budget = check.budget_for(&call(&side, &payload));
            println!("{} | {} | {:.1} | {:.1} | {starts} | {} ms, {}", check.name(), label(&payload), times[RUNS / 2], times[RUNS - 1], budget.ms, budget.starts);
        }
    }
}

#[test]
fn an_ordinary_event_passes_every_hook_and_starts_no_program() {
    let side = world();
    let runner = runner_with(None);
    let mut wrong = Vec::new();
    for payload in events(&side) {
        let answer = || runner.answer(&call(&side, &payload)).expect("every hook has a port");
        answer();
        let answered = answer();
        let whole = answered.runs.iter().filter(|run| run.hook != WHOLE_EVENT && run.starts > run.budget.starts).count();
        let starters: Vec<String> = answered.runs.iter().filter(|run| run.starts > 0).map(|run| format!("{} {}", run.hook, run.starts)).collect();
        if (answered.outcome.status != 0) != refused(&payload) || whole > 0 || !answered.failures.is_empty() {
            wrong.push(format!("{}: status {}, starts {starters:?}, {:?} {}", label(&payload), answered.outcome.status, answered.failures, answered.outcome.stderr));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn on_every_event_a_check_that_panics_stops_no_other() {
    let side = world();
    for payload in events(&side) {
        let Some(first) = wired(&payload).into_iter().next() else { continue };
        let runner = runner_with(Some(Box::leak(Box::new(Panics(first)))));
        let answered = runner.answer(&call(&side, &payload)).expect("the event is answered");
        let ran: Vec<&str> = answered.runs.iter().map(|run| run.hook).collect();
        // The web UI's rider runs once in ten seconds, whatever the event.
        for hook in wired(&payload).into_iter().filter(|hook| *hook != "web-ui-ensure") {
            assert!(ran.contains(&hook), "{}: {hook} did not run beside {first}: {ran:?}", label(&payload));
        }
        assert_eq!(answered.failures.iter().filter(|failure| failure.check == "panics").count(), 1, "{}", label(&payload));
    }
}
