//! The port beside hooks/agent-roster.mjs, the record across a restart, and what an ordinary call costs.

use hook_agent_roster::task_kill::{kill_in, snippet};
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

#[test]
fn a_gone_owners_shell_tree_is_ended_and_nothing_else() {
    let process = |pid, ppid, name: &str, command: &str| Proc { pid, ppid, name: name.into(), command: command.into(), ..Proc::default() };
    let table = [
        process(10, 1, "claude.exe", "claude"),
        process(20, 10, "bash.exe", "bash -c source .claude/shell-snapshots/snapshot-bash-1.sh && eval 'sleep 600 && echo \"done\"'"),
        process(30, 20, "sleep.exe", "sleep 600"),
        process(40, 10, "bash.exe", "bash -c source .claude/shell-snapshots/snapshot-bash-1.sh && eval 'ls'"),
    ];
    let orphan = |id: &str, command: &str| Orphan { id: id.into(), command: command.into(), ..Orphan::default() };
    let orphans = [orphan("b1", "sleep 600 && echo \"done\""), orphan("b2", "ls"), orphan("b3", "node scripts/broker/broker.mjs --serve")];
    let mut killed = Vec::new();
    let ended = kill_in(&table, &orphans, 999, &mut |pid| {
        killed.push(pid);
        Ok(())
    });
    assert_eq!(ended, [("b1".to_string(), 2)]);
    assert_eq!(killed, [30, 20]);
    assert!(snippet("node scripts/broker/wait.mjs job-1").is_some());
}
