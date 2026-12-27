//! Each rider against its script: the launcher runs a rider only after its carrier, so the script is run by itself.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::SystemTime;

use hook_core::budget::Budget;
use hook_core::testing::TestCall;
use hook_core::Check;
use hook_parity::{js_hook, kit_root, Side};
use hook_riders::CHECKS;
use kit_base::Clock;
use serde_json::{json, Value};

/// What a hook gave: a refusal, the context for the session and the line for the user.
type Said = (String, String, String);

fn rider(name: &str) -> &'static dyn Check {
    *CHECKS.iter().find(|check| check.name() == name).expect("a listed rider")
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as i64
}

/// Fixture folders and question ids differ between the two ways.
fn plain(text: &str) -> String {
    let words = text.replace("\\\\", "/").replace('\\', "/");
    let words = words.split(' ').map(|word| if word.starts_with("qa-") { "ID" } else { word });
    let mut out = words.collect::<Vec<_>>().join(" ");
    while let Some(start) = out.find("kit-parity-") {
        let end = out[start..].find('/').map_or(out.len(), |end| start + end);
        out.replace_range(start..end, "SIDE");
    }
    out
}

fn javascript(name: &str, side: &Side, payload: &Value) -> Said {
    let mut child = Command::new("node")
        .arg(js_hook(name))
        .current_dir(&side.repo)
        .env_clear()
        .envs(side.env.iter())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node");
    child.stdin.take().unwrap().write_all(payload.to_string().as_bytes()).unwrap();
    let done = child.wait_with_output().unwrap();
    let printed: Value = serde_json::from_slice(&done.stdout).unwrap_or(Value::Null);
    let text = |pointer: &str| plain(printed.pointer(pointer).and_then(Value::as_str).unwrap_or(""));
    let refusal = if done.status.code() == Some(2) { plain(&String::from_utf8_lossy(&done.stderr)) } else { String::new() };
    (refusal, text("/hookSpecificOutput/additionalContext"), text("/systemMessage"))
}

fn call(side: &Side, payload: &Value) -> TestCall {
    let call = TestCall::new(payload.clone()).cwd(&side.repo).kit_root(&kit_root()).now_ms(now_ms());
    side.env.iter().fold(call, |call, (name, value)| call.env(name, value))
}

fn rust(name: &str, side: &Side, payload: &Value) -> Said {
    let mut call = call(side, payload).build();
    call.clock = Clock::system();
    let answer = rider(name).run(&call).expect("a verdict");
    let text = |given: Option<String>| plain(&given.unwrap_or_default());
    (text(answer.refusal), text(answer.context), text(answer.user_message))
}

/// Runs both ways on the same events, one fixture each, and gives what the port said to each event.
fn agree(name: &str, seed: impl Fn(&Side), events: &[Value]) -> Vec<Said> {
    let sides = [Side::new("js"), Side::new("rs")];
    let said = sides.each_ref().map(|side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        seed(side);
        let at = |event: &Value| serde_json::from_str::<Value>(&event.to_string().replace("$DIR", &side.dir.replace('\\', "/"))).unwrap();
        events.iter().map(|event| if side.dir == sides[0].dir { javascript(name, side, &at(event)) } else { rust(name, side, &at(event)) }).collect::<Vec<_>>()
    });
    let [theirs, ours] = said;
    assert_eq!(ours, theirs, "{name}");
    ours
}

fn prompt(text: &str) -> Value {
    json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s1", "prompt": text })
}

#[test]
fn a_question_is_recorded_and_one_already_held_is_not() {
    let said = agree("asked-capture", |_| {}, &[prompt("why does the loader stall on start?"), prompt("why does the loader stall on start?"), prompt("go")]);
    assert!(said[0].1.contains("why does the loader stall on start?"), "{said:?}");
    assert_eq!((said[1].1.as_str(), said[2].1.as_str()), ("", ""));
}

#[test]
fn a_question_typed_while_a_turn_runs_is_recorded_at_the_next_tool_call() {
    let at = chrono_text();
    let row = json!({ "type": "user", "timestamp": at, "origin": { "kind": "human" }, "message": { "content": "what does the cache hold?" } });
    let read = json!({ "hook_event_name": "PostToolUse", "session_id": "s1", "tool_name": "Read", "tool_input": {}, "transcript_path": "$DIR/t.jsonl" });
    let said = agree("asked-capture", |side| side.write("t.jsonl", &format!("{row}\n")), &[read.clone(), read]);
    assert!(said[0].1.contains("what does the cache hold?"), "{said:?}");
    assert_eq!(said[1].1, "");
}

fn chrono_text() -> String {
    kit_base::iso_time::iso_string(now_ms())
}

#[test]
fn a_session_near_its_handoff_limit_is_told_once() {
    let seed = |side: &Side| {
        let work = json!({ "handoffAt": "", "workMs": 30 * 3_600_000_i64, "firstMs": 0, "lastBeatMs": 0 });
        let root = side.repo.clone();
        let turns = kit_store::turn_state::TurnStore { dir: format!("{}/state", side.dir), uid: None, dry_run: false };
        turns.write(&root, &work, "uat-day");
    };
    let said = agree("uat-due-notice", seed, &[prompt("go"), prompt("go")]);
    assert!(said[0].1.contains("OVERDUE"), "{said:?}");
    assert_eq!(said[1].1, "");
}

#[test]
fn a_capability_table_out_of_date_is_told_to_both_once() {
    let table = "dispatch:\n  refresh_days: 7\n  aliases:\n    opus: claude-opus-4-8\n  jobs:\n    plan: { family: opus, as_of: 2026-01-01, use: \"plans\" }\n";
    let seed = |side: &Side| side.write("ladder/.ai/config.yml", table);
    let sides = [Side::new("js"), Side::new("rs")];
    let said = sides.each_ref().map(|side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        seed(side);
        let mut named = Side { dir: side.dir.clone(), repo: side.repo.clone(), store: side.store.clone(), env: side.env.clone() };
        named.env.set("CLAUDE_KIT_LADDER_ROOT", &format!("{}/ladder", side.dir));
        let run = if side.dir == sides[0].dir { javascript } else { rust };
        let said = [run("capability-stale-notice", &named, &prompt("go")), run("capability-stale-notice", &named, &prompt("go"))];
        std::mem::forget(named);
        said
    });
    assert_eq!(said[1], said[0]);
    assert!(said[1][0].2.contains("Model table out of date"), "{said:?}");
    assert_eq!(said[1][1], Said::default());
}

#[test]
fn a_prompt_carries_the_reply_shape_unless_it_asks_for_a_long_reply() {
    let said = agree("reply-shape-notice", |_| {}, &[prompt("fix the loader"), prompt("walk me through the loader")]);
    assert!(said[0].1.starts_with("Closing reply shape"), "{said:?}");
    assert_eq!(said[1].1, "");
}

#[test]
fn a_repeated_refusal_is_named_once_per_further_refusal() {
    let block = json!({ "at": 1, "kind": "block", "session": "s1", "check": "store-grep", "project": "p", "line": "BLOCKED" });
    let seed = |side: &Side| side.write("reap/gate-strictness.jsonl", &format!("{block}\n{block}\n"));
    let said = agree("habit-reminder-notice", seed, &[prompt("go"), prompt("go")]);
    assert!(said[0].1.starts_with("Refused 2 times this session by store-grep."), "{said:?}");
    assert_eq!(said[1].1, "");
}

#[test]
fn a_held_fault_is_told_once() {
    let seed = |side: &Side| side.write("home/.claude/claude-kit-check-faults/s1.jsonl", "\"a check failed\"\n\"a check failed\"\n");
    let said = agree("check-fault-notice", seed, &[prompt("go"), prompt("go")]);
    assert_eq!((said[0].1.as_str(), said[1].1.as_str()), ("a check failed", ""));
}

fn ended() -> Value {
    json!({ "hook_event_name": "SubagentStop", "session_id": "s1", "agent_id": "a1", "agent_transcript_path": "$DIR/a.jsonl" })
}

fn agent_rows(report: &str) -> String {
    let refused = "PreToolUse:Bash hook error: BLOCKED: no tree search (id: source-discovery)";
    let rows = [
        json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": refused }] } }),
        json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": report }] } }),
    ];
    rows.iter().map(|row| format!("{row}\n")).collect()
}

#[test]
fn a_report_that_names_no_block_is_held_and_one_that_does_passes() {
    let held = agree("blocks-hit-check", |side| side.write("a.jsonl", &agent_rows("Done.")), &[ended()]);
    assert!(held[0].0.contains("source-discovery"), "{held:?}");
    let named = "Done.\nBlocks hit: source-discovery (gate too strict): used q";
    let passed = agree("blocks-hit-check", |side| side.write("a.jsonl", &agent_rows(named)), &[ended()]);
    assert_eq!(passed[0], Said::default());
}

/// A resumed agent stops again, its earlier report still in the transcript.
#[test]
fn a_report_calling_a_check_too_strict_counts_once_however_often_its_agent_stops() {
    let side = Side::new("strict");
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("a.jsonl", &agent_rows("Done.\nBlocks hit: source-discovery (gate too strict): used q"));
    let stop = json!({ "hook_event_name": "SubagentStop", "session_id": "s1", "agent_id": "a1", "agent_transcript_path": format!("{}/a.jsonl", side.dir) });
    for _ in 0..3 {
        assert_eq!(rust("blocks-hit-check", &side, &stop), Said::default());
    }
    let kept = std::fs::read_to_string(format!("{}/reap/gate-strictness.jsonl", side.dir)).expect("a verdict");
    assert_eq!(kept.lines().count(), 1, "{kept}");
}

#[test]
fn an_ordinary_event_costs_each_rider_little() {
    let side = Side::new("cost");
    // A web server that runs, so that none is started.
    side.write("home/.claude/claude-kit-web/server.json", &json!({ "pid": std::process::id(), "port": 1 }).to_string());
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("a.jsonl", &agent_rows("Done.").replace("hook error", "error").repeat(1_000));
    let ended: Value = serde_json::from_str(&ended().to_string().replace("$DIR", &side.dir.replace('\\', "/"))).unwrap();
    for check in CHECKS {
        let event = if check.name() == "blocks-hit-check" { &ended } else { &prompt("walk me through it") };
        call(&side, event).assert_within(*check, Budget::ORDINARY).expect("an ordinary event");
    }
}
