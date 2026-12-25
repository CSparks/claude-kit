//! The port beside hooks/agent-roster.mjs, the record across a restart, and what an ordinary call costs.

use hook_agent_roster::task_kill::{end_left_shells, end_shell_of};
use hook_agent_roster::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_parity::{check_cases, kit_root, tool_call};
use hook_session_rules::process_tree::Proc;
use kit_store::questions::orphan_shells::Orphan;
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

#[test]
fn an_ordinary_launch_starts_no_program() {
    let repo = adopted_repo("roster-cost");
    let event = post("Agent", json!({ "description": "look at KIT-T1", "prompt": "look", "model": "haiku" }), json!({ "agentId": "a1" }));
    let call = TestCall::new(event).cwd(&repo.path("repo")).kit_root(&kit_root()).env("CLAUDE_HOME", &repo.path("home"));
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

fn ended(table: &[Proc], holders: &[u32]) -> Result<Vec<u32>, String> {
    let mut asked = Vec::new();
    end_shell_of(table, holders, ME, &mut |p| {
        asked.push(p.pid);
        Ok(true)
    })?;
    Ok(asked)
}

#[test]
fn a_stopped_agents_build_is_ended_and_no_other_agents() {
    // What reads the output file from outside holds it too, and is no part of the call.
    assert_eq!(ended(&two_builds(), &[10, 20, 21, 22, 40]), Ok(vec![22, 21, 20]));
}

/// The build shim runs cargo under the build queue's own runner.
#[test]
fn a_build_that_went_through_the_build_queue_is_left_whole() {
    let mut table = two_builds();
    table[3] = process(22, 21, "node.exe", "node /d/kit/bin/build-shims/../../scripts/broker/build-run.mjs cargo test");
    table.push(process(23, 22, "cargo.exe", "cargo test"));
    let why = ended(&table, &[20, 21, 22, 23]).expect_err("left");
    assert!(why.contains("a build queue process"), "{why}");
}

#[test]
fn nothing_is_ended_unless_one_shell_of_a_claude_is_certain() {
    let table = two_builds();
    assert_eq!(ended(&table, &[]), Ok(vec![]), "it had ended");
    assert_eq!(ended(&table, &[10, 5555]), Ok(vec![]), "a claude and one that has gone");
    assert!(ended(&table, &[20, 21, 30]).is_err(), "two shells hold it");
    assert!(ended(&table, &[40]).is_err(), "only a reader is left");
    assert!(ended(&table, &[21, 22]).is_err(), "no shell a Claude started itself");
    let with = |more: Proc| [table.clone(), vec![more]].concat();
    assert!(ended(&with(process(50, 22, "claude.exe", "claude -p")), &[20]).is_err(), "a claude below it");
    assert!(ended(&with(process(51, 22, "node.exe", "node scripts/broker/broker.mjs")), &[20]).is_err(), "a build queue below it");
    let mut hidden = table.clone();
    hidden[0].started_ms = 0.0;
    assert!(ended(&hidden, &[20]).is_err(), "its Claude's start is not known");
    // The claude's pid went to a later one.
    hidden[0].started_ms = 25_000.0;
    assert!(ended(&hidden, &[20]).is_err());
}

#[cfg(windows)]
#[test]
fn the_process_that_holds_a_file_is_found_by_it_and_a_shell_of_no_claude_is_left() {
    let dir = TempDir::new("held");
    dir.write("b1.output", "");
    dir.write("b2.output", "");
    let file = std::fs::OpenOptions::new().append(true).open(dir.path("b1.output")).expect("the output file");
    let mut child = std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(file).spawn().expect("a child");
    let orphan = |id: &str| Orphan { id: id.into(), file: dir.path(&format!("{id}.output")), slug_folder: true, ..Orphan::default() };
    let env = kit_base::Env::from_process();
    let done = end_left_shells(&[orphan("b1"), orphan("b2")], &dir.path(""), &env);
    let elsewhere = end_left_shells(&[Orphan { slug_folder: false, ..orphan("b1") }], &dir.path(""), &env);
    let runs = child.try_wait().expect("asked").is_none();
    let pid = child.id();
    child.kill().expect("this test's own child");
    child.wait().expect("ended");
    assert!(runs && done.ended.is_empty(), "{done:?}");
    assert_eq!(done.lines, [format!("left its background command b1 running: process {pid} holds its output, and no shell of a Claude does")]);
    assert_eq!((elsewhere.ended.len(), elsewhere.lines), (0, vec!["left its background command b1 running: its output is not in the folder named after this project".to_string()]));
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
    let links = hook_session_rules::machine::shell_links(&cwd, &env).expect("the shells");
    let table = hook_session_rules::machine::with_links(&hook_session_rules::machine::table().expect("a table"), &links);
    let shell = hook_agent_roster::task_kill::call_shell(&table, &holders).expect("certain").expect("running");
    println!("DRY LOOK: {} holders, shell {} {} below claude {}", holders.len(), shell.pid, shell.name, shell.ppid);
    let refused = end_shell_of(&table, &holders, std::process::id(), &mut |_| panic!("a dry look ends nothing"));
    println!("DRY LOOK: {refused:?}");
    assert!(refused.is_err(), "this test runs inside that call");
}
