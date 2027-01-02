//! The port beside hooks/agent-roster.mjs, the record across a restart, and what an ordinary call costs.

use hook_agent_roster::left_shells::line_for;
use hook_agent_roster::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_parity::{check_cases, kit_root, tool_call};
use hook_session_rules::process_tree::Proc;
use kit_store::tickets::agent_roster::{partition_agents, read_agents, AGENT_ROSTER_TAIL};
use serde_json::{json, Value};

const CONFIG: &str = "ids:\n  key: \"KIT\"\n";

fn post(tool: &str, input: Value, response: Value) -> Value {
    let mut event = tool_call(tool, input);
    event["hook_event_name"] = "PostToolUse".into();
    event["tool_response"] = response;
    event
}

#[test]
fn the_port_answers_as_the_hook_does() {
    let launch = json!({ "description": "[Sonnet 5.5] fix KIT-T1", "prompt": "[job: fix] [read-only: a look] fix KIT-T1", "subagent_type": "general-purpose", "model": "sonnet" });
    let reports = check_cases(
        CHECK,
        |side| {
            side.write("repo/.ai/config.yml", CONFIG);
        },
        &[
            post("Agent", launch, json!({ "agentId": "a1", "resolvedModel": "claude-sonnet-5-5", "totalTokens": 12 })),
            post("Agent", json!({ "description": "no ticket", "model": "opus" }), json!({ "agentId": "a2" })),
            post("Agent", json!({ "description": "unknown", "model": "nope-9" }), json!({ "agentId": "a3" })),
            post("TaskStop", json!({ "task_id": "a1" }), json!({})),
            json!({ "hook_event_name": "SubagentStop", "agent_id": "a9", "agent_type": "general-purpose" }),
        ],
    );
    assert_eq!(reports[2].javascript.status, 2, "the case meant to refuse does");
    for report in &reports {
        report.assert_passes();
    }
}

fn run(repo: &TempDir, event: Value) {
    let call = TestCall::new(event).cwd(&repo.path("repo")).kit_root(&kit_root()).env("CLAUDE_HOME", &repo.path("home")).env("CLAUDE_KIT_HOLDERS_DIR", &repo.path("holders"));
    call.run(CHECK).expect("the check runs");
}

fn roster(repo: &TempDir) -> (Vec<String>, Vec<String>) {
    let parts = partition_agents(read_agents(&repo.path("repo"), AGENT_ROSTER_TAIL, None), hook_core::testing::TEST_NOW_MS);
    let ids = |rows: &[serde_json::Map<String, Value>]| rows.iter().filter_map(|r| r["id"].as_str().map(str::to_string)).collect();
    (ids(&parts.in_flight), ids(&parts.finished))
}

fn adopted_repo(label: &str) -> TempDir {
    let dir = TempDir::new(label);
    dir.write("repo/.ai/config.yml", CONFIG);
    let made = kit_base::exec::git_try(&["init", "-q"], &dir.path("repo"), &kit_base::Env::from_process());
    assert!(made.ok, "{}", made.out);
    dir
}

/// Each event is run by a fresh call with nothing carried over, as after a restart of the service.
#[test]
fn a_restart_or_a_second_delivery_neither_loses_nor_doubles_an_agent() {
    let repo = adopted_repo("roster");
    let input = json!({ "description": "look at KIT-T1", "prompt": "look", "model": "haiku" });
    let mut named = post("Agent", input.clone(), json!({ "agentId": "a1" }));
    named["session_id"] = "s1".into();
    let mut unnamed = post("Agent", input, json!({}));
    unnamed["tool_use_id"] = "toolu_9".into();
    for event in [&named, &named, &unnamed, &unnamed] {
        run(&repo, event.clone());
    }
    assert_eq!(roster(&repo), (vec!["a1".to_string(), "agent-toolu_9".to_string()], vec![]));

    let stop = json!({ "hook_event_name": "SubagentStop", "agent_id": "a1" });
    for event in [stop.clone(), stop, named] {
        run(&repo, event);
    }
    assert_eq!(roster(&repo), (vec!["agent-toolu_9".to_string()], vec!["a1".to_string()]), "a late dispatch row never reopens a stopped agent");
}

/// Another agent whose transcript fell silent without a stop is closed too, and one still at work is left.
#[test]
fn a_stop_records_what_the_agent_cost_and_closes_the_dead_ones() {
    let repo = adopted_repo("roster-stop");
    let two_hours_ago = "2026-01-02T01:04:05.678Z";
    let rows = ["a1", "dead1", "busy1"].map(|id| json!({ "ts": two_hours_ago, "id": id, "status": "in-flight", "model": "opus", "tickets": ["KIT-T1"] }).to_string());
    repo.write("repo/.ai/agents.jsonl", &format!("{}\n", rows.join("\n")));
    let transcript = |id: &str, minutes_silent: u64| {
        let said = json!({ "type": "assistant", "timestamp": two_hours_ago, "message": { "id": "m1", "model": "claude-opus-5-6", "usage": { "input_tokens": 7, "output_tokens": 5 }, "content": [{ "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "ls" } }] } });
        let file = repo.write(&format!("home/projects/p/s1/subagents/agent-{id}.jsonl"), &format!("{said}\n"));
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(hook_core::testing::TEST_NOW_MS as u64) - std::time::Duration::from_secs(minutes_silent * 60);
        std::fs::File::options().write(true).open(&file).and_then(|open| open.set_modified(at)).expect("the time is set");
        file
    };
    transcript("dead1", 90);
    transcript("busy1", 1);
    run(&repo, json!({ "hook_event_name": "SubagentStop", "agent_id": "a1", "agent_transcript_path": transcript("a1", 0) }));

    let rows = read_agents(&repo.path("repo"), AGENT_ROSTER_TAIL, None);
    let row = |id: &str| rows.iter().find(|row| row["id"] == id).unwrap_or_else(|| panic!("no row of {id}"));
    assert_eq!((&row("dead1")["status"], &row("busy1")["status"]), (&json!("stale"), &json!("in-flight")));
    let ended = row("a1");
    assert_eq!((&ended["status"], &ended["tokens"], &ended["toolCalls"], &ended["model"]), (&json!("done"), &json!(12), &json!(1), &json!("opus")));
    let ledger = std::fs::read_to_string(repo.path("repo/.ai/dispatch-outcomes.jsonl")).expect("a ledger");
    assert!(ledger.contains("\"tickets\":[\"KIT-T1\"]") && ledger.lines().count() == 1, "{ledger}");
    assert!(ledger.contains("\"steps\":1,\"average_context\":7,\"reread_tokens\":0,\"full_rebuilds\":0"), "{ledger}");
}

#[test]
fn the_stop_of_a_wasteful_run_keeps_a_line_for_the_coordinator() {
    let repo = adopted_repo("roster-wasteful");
    let step = |at: usize, new: u64, read: u64| {
        let usage = json!({ "cache_creation_input_tokens": new, "cache_read_input_tokens": read });
        format!("{}\n", json!({ "type": "assistant", "message": { "id": format!("m{at}"), "usage": usage, "content": [] } }))
    };
    let stop = |id: &str, rows: String| {
        let file = repo.write(&format!("home/projects/p/s1/subagents/agent-{id}.jsonl"), &rows);
        let event = json!({ "hook_event_name": "SubagentStop", "session_id": "s1", "agent_id": id, "agent_transcript_path": file });
        let call = [("CLAUDE_HOME", "home"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_TURN_STATE", "state"), ("CLAUDE_KIT_LADDER_ROOT", "ladder")]
            .iter()
            .fold(TestCall::new(event).cwd(&repo.path("repo")).kit_root(&kit_root()), |call, (name, folder)| call.env(name, &repo.path(folder)));
        call.run(CHECK).expect("the check runs");
    };
    // A large context built once is no waste; the same context built again three times is.
    stop("large1", (1..=4).map(|at| step(at, 1_000, 900_000)).collect());
    stop("rebuilt1", (1..=4).map(|at| step(at, 60_000, 0)).collect());
    let state = repo.path("state");
    let lines = kit_store::agent_size::take_notices(&kit_base::Env::from_pairs([("CLAUDE_KIT_TURN_STATE", state.as_str())]), "s1");
    assert!(lines.len() == 1 && lines[0].contains("rebuilt1") && lines[0].contains("3 full rebuild"), "{lines:?}");
}

#[test]
fn an_ordinary_launch_starts_no_program() {
    let repo = adopted_repo("roster-cost");
    let event = post("Agent", json!({ "description": "look at KIT-T1", "prompt": "look", "model": "haiku" }), json!({ "agentId": "a1" }));
    let call = TestCall::new(event).cwd(&repo.path("repo")).kit_root(&kit_root()).env("CLAUDE_HOME", &repo.path("home"));
    call.assert_within(CHECK, CHECK.budget()).expect("the check runs");
}

/// Every session of the machine has a folder per project under the tasks base, so it holds hundreds.
#[test]
fn the_end_of_an_agent_with_a_shell_stays_inside_the_budget_beside_many_project_folders() {
    let repo = adopted_repo("roster-folders");
    for n in 0..5000 {
        std::fs::create_dir_all(repo.path(&format!("tasks/project{n}/other-session"))).expect("made");
    }
    let line = |value: Value| format!("{value}\n");
    let transcript = line(json!({ "message": { "content": [{ "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "ping", "run_in_background": true } }] } }))
        + &line(json!({ "toolUseResult": { "backgroundTaskId": "bgone12" }, "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": "running" }] } }));
    repo.write("home/projects/p/s1/subagents/agent-a1.jsonl", &transcript);
    // The harness writes to a folder named by a hash, not by the project: found once, it is asked first.
    repo.write("tasks/4770acc3d7bcc157/s1/tasks/bgone12.output", "[exited with code 0]\n");
    let event = json!({ "hook_event_name": "SubagentStop", "session_id": "s1", "agent_id": "a1", "agent_transcript_path": repo.path("home/projects/p/s1/subagents/agent-a1.jsonl") });
    let call = [("CLAUDE_HOME", "home"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_TASKS_BASE", "tasks"), ("CLAUDE_KIT_REAP_STAMP_DIR", "state")]
        .iter()
        .fold(TestCall::new(event).cwd(&repo.path("repo")).kit_root(&kit_root()), |call, (name, folder)| call.env(name, &repo.path(folder)));
    call.assert_within(CHECK, CHECK.budget()).expect("the check runs");
}

const BUILD: &str = "bash -c source .claude/shell-snapshots/snapshot-bash-1.sh && eval 'export CLAUDE_KIT_BUILD_WRITER=session|";
const ME: u32 = 999;

fn process(pid: u32, ppid: u32, name: &str, command: &str) -> Proc {
    Proc { pid, ppid, name: name.into(), started_ms: f64::from(pid) * 1000.0, cpu_ms: 0.0, command: command.into() }
}

/// Two agents' builds in one session: each a launcher shell, the shell below it and a cargo.
fn two_builds() -> Vec<Proc> {
    let shell = |agent: &str| format!("{BUILD}{agent}; cargo test'");
    vec![
        process(10, 1, "claude.exe", "claude"),
        process(20, 10, "bash.exe", &shell("a1")),
        process(21, 20, "bash.exe", &shell("a1")),
        process(22, 21, "cargo.exe", "cargo test"),
        process(30, 10, "bash.exe", &shell("a2")),
        process(31, 30, "bash.exe", &shell("a2")),
        process(32, 31, "cargo.exe", "cargo test"),
        process(40, 1, "tail.exe", "tail -f b1.output"),
        process(ME, 1, "hook-service.exe", "hook-service"),
    ]
}

fn told(table: &[Proc], holders: &[u32]) -> Option<String> {
    line_for(table, holders, "a1 (fix KIT-T1)", ("b1", "cargo test"), ME)
}

#[test]
fn a_stopped_agents_build_is_named_and_nothing_is_ended() {
    // What reads the output file from outside holds it too, and is no part of the call.
    let line = told(&two_builds(), &[10, 20, 21, 22, 40]).expect("it runs");
    let by_hand = if cfg!(windows) { "taskkill /PID 20 /T /F" } else { "kill 20" };
    assert_eq!(line, format!("agent a1 (fix KIT-T1) stopped and left b1 running, shell 20: cargo test. End it with TaskStop b1 in its session, or with: {by_hand}. [pid 20 since 20000]"));
}

#[test]
fn a_tree_with_a_claude_or_a_build_queue_in_it_is_not_offered_for_ending_by_pid() {
    for (name, command) in [("claude.exe", "claude -p"), ("node.exe", "node /d/kit/scripts/broker/build-run.mjs cargo test")] {
        let table = [two_builds(), vec![process(50, 22, name, command)]].concat();
        let line = told(&table, &[20]).expect("it runs");
        assert!(line.contains("TaskStop b1 in its session, not by its pid: its tree holds") && !line.contains("taskkill"), "{line}");
    }
}

#[test]
fn a_shell_is_named_only_when_one_of_a_claude_is_certain() {
    let table = two_builds();
    assert_eq!((told(&table, &[]), told(&table, &[10, 5555])), (None, None), "it had ended");
    let uncertain = |table: &[Proc], holders: &[u32]| told(table, holders).is_some_and(|line| line.contains("Its shell is not certain") && !line.contains("End it"));
    assert!(uncertain(&table, &[20, 21, 30]), "two shells hold it");
    assert!(uncertain(&table, &[40]), "only a reader is left");
    assert!(uncertain(&table, &[21, 22]), "no shell a Claude started itself");
    let mut hidden = table.clone();
    hidden[0].started_ms = 0.0;
    assert!(uncertain(&hidden, &[20]), "its Claude's start is not known");
    // The claude's pid went to a later one.
    hidden[0].started_ms = 25_000.0;
    assert!(uncertain(&hidden, &[20]));
}

/// An agent stops with a call whose output file a child of this test holds.
#[cfg(windows)]
#[test]
fn an_agent_that_stops_leaves_its_command_running_and_told() {
    let repo = adopted_repo("held");
    let line = |value: Value| format!("{value}\n");
    let transcript = line(json!({ "message": { "content": [{ "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "ping  -n 30\n127.0.0.1", "run_in_background": true } }] } }))
        + &line(json!({ "toolUseResult": { "backgroundTaskId": "bheld12" }, "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": "running" }] } }));
    repo.write("home/projects/p/s1/subagents/agent-a1.jsonl", &transcript);
    // The folder of a session is a hash, not the project's name.
    repo.write("tasks/4770acc3d7bcc157/s1/tasks/bheld12.output", "");
    let file = std::fs::OpenOptions::new().append(true).open(repo.path("tasks/4770acc3d7bcc157/s1/tasks/bheld12.output")).expect("the output file");
    let mut child = std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(file).spawn().expect("a child");
    let event = json!({ "hook_event_name": "SubagentStop", "session_id": "s1", "agent_id": "a1", "agent_transcript_path": repo.path("home/projects/p/s1/subagents/agent-a1.jsonl") });
    let call = TestCall::new(event).now_ms(now_ms()).cwd(&repo.path("repo")).kit_root(&kit_root());
    let call = [("CLAUDE_HOME", "home"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_TASKS_BASE", "tasks"), ("CLAUDE_KIT_REAP_STAMP_DIR", "state")]
        .iter()
        .fold(call, |call, (name, folder)| call.env(name, &repo.path(folder)));
    let answer = call.run(CHECK);
    let runs = child.try_wait().expect("asked").is_none();
    let pid = child.id();
    child.kill().expect("this test's own child");
    child.wait().expect("ended");
    let report = std::fs::read_to_string(repo.path("state/orphan-reaper.report")).unwrap_or_default();
    assert!(runs, "nothing is ended: {answer:?}");
    assert_eq!(report, format!("agent a1 stopped and may have left bheld12 running: ping -n 30 127.0.0.1. Its shell is not certain: process {pid} holds its output, and no shell of a Claude does.\n"));
}

#[test]
fn an_agent_list_that_cannot_be_written_is_a_fault() {
    let repo = adopted_repo("roster-shut");
    // A folder stands where the list should be.
    repo.write("repo/.ai/agents.jsonl/x", "");
    let events = [
        post("Agent", json!({ "description": "look at KIT-T1", "prompt": "look", "model": "haiku" }), json!({ "agentId": "a1" })),
        json!({ "hook_event_name": "SubagentStop", "agent_id": "a1" }),
    ];
    for event in events {
        let call = TestCall::new(event).cwd(&repo.path("repo")).kit_root(&kit_root()).env("CLAUDE_HOME", &repo.path("home")).env("CLAUDE_KIT_HOLDERS_DIR", &repo.path("holders"));
        let answer = call.run(CHECK).expect("the check runs");
        assert!(answer.faults.iter().any(|f| f.check == "roster-row" && f.message.contains("agents.jsonl")), "{answer:?}");
    }
}

/// `KIT_CALL_OUTPUT` names a running call's output file. Prints the shell found for it. Ends nothing.
#[test]
#[ignore = "reads the real machine; run by name from a Bash call"]
fn a_dry_look_at_the_shell_of_a_real_call() {
    let env = kit_base::Env::from_process();
    let cwd = env.temp_dir();
    let holders = hook_agent_roster::file_holders::holders_of(env.get("KIT_CALL_OUTPUT").expect("the file"), &cwd, &env).expect("the holders");
    let table = hook_session_rules::machine::table().expect("a table");
    let line = line_for(&table, &holders, "a1", ("b1", "this call"), std::process::id()).expect("it runs");
    println!("DRY LOOK: {} holders; {:?}", holders.len(), hook_session_rules::reap_notes::told(&line, now_ms(), &hook_session_rules::machine::started_of));
    assert!(line.contains("left b1 running, shell"), "{line}");
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("after 1970").as_millis() as i64
}
