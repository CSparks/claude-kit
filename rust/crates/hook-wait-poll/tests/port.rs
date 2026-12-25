use hook_core::testing::{TempDir, TestCall};
use hook_parity::{shell_reports, Pair};
use hook_wait_poll::CHECK;
use serde_json::{json, Value};

const CONFIG: &str = "ids:\n  key: \"T\"\n";

/// A difference in a state file alone passes: its name holds each fixture's own path, which the comparison does not blank,
/// and the hook writes an unchanged state where the port writes none. Status and both texts are compared before any file.
fn unless_state_file(why: &str) -> bool {
    !why.contains(" differs: state/")
}

/// The statuses of a run of calls in one pair of fixtures, each compared with the hook.
fn statuses(calls: &[(&str, Value)]) -> Vec<i32> {
    let pair = Pair::new(|side| side.write("repo/.ai/config.yml", CONFIG));
    let step = |(tool, input): &(&str, Value)| {
        let report = pair.compare(CHECK, |side| {
            json!({ "hook_event_name": "PreToolUse", "session_id": "parity", "cwd": side.repo, "tool_name": tool, "tool_input": input })
        });
        assert!(report.verdict.as_ref().err().is_none_or(|why| !unless_state_file(why)), "{:?}", report.verdict);
        report.javascript.status
    };
    calls.iter().map(step).collect()
}

#[test]
fn the_third_offence_on_a_task_output_is_refused() {
    let read = ("Read", json!({ "file_path": "/x/tasks/abc.output" }));
    let cat = ("Bash", json!({ "command": "cat /x/tasks/abc.output" }));
    assert_eq!(statuses(&[read.clone(), cat.clone(), read.clone(), cat, read]), [0, 0, 0, 0, 2]);
}

#[test]
fn sleep_loops_count_and_other_commands_do_not() {
    let looping = ("Bash", json!({ "command": "until grep done target/build.log; do sleep 5; done" }));
    let finished = ("Bash", json!({ "command": "sleep 5; cat target/broker/finished.log" }));
    let plain = ("Bash", json!({ "command": "sleep 1 && echo ok" }));
    let ambiguous = ("Bash", json!({ "command": "tail 'x /x/tasks/q.output" }));
    let powershell = ("PowerShell", json!({ "command": "Start-Sleep 5; Get-Content build/out.log" }));
    let marked = ("Bash", json!({ "command": "sleep 9; cat target/x.log # claude-kit-ignore wait-poll" }));
    assert_eq!(statuses(&[finished, plain, marked, looping.clone(), ambiguous, powershell, looping]), [0, 0, 0, 0, 0, 0, 2]);
}

#[test]
fn the_ready_shell_calls_agree() {
    let differing: Vec<String> = shell_reports(CHECK)
        .into_iter()
        .filter_map(|(name, _, report)| report.verdict.err().filter(|why| unless_state_file(why)).map(|why| format!("{name}: {why}")))
        .collect();
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}

#[test]
fn an_ordinary_call_starts_nothing() {
    let repo = TempDir::new("poll");
    let call = json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Read", "tool_input": { "file_path": "src/a.rs" } });
    TestCall::new(call).cwd(&repo.path("")).assert_within(CHECK, CHECK.budget()).expect("judged");
}
