//! A reply that names a kit bug as known while no fix runs is warned, not held (KIT-D229). The port alone.

use hook_core::testing::{TempDir, TestCall};
use hook_open_fault_dispatch::CHECK;
use serde_json::json;

fn stop(temp: &TempDir, reply: &str) -> String {
    temp.write("repo/.ai/config.yml", "");
    let init = std::process::Command::new("git").args(["init", "-q", &temp.path("repo")]).status().expect("git runs");
    assert!(init.success());
    temp.write("t.jsonl", "");
    let payload = json!({ "hook_event_name": "Stop", "session_id": "live", "last_assistant_message": reply,
        "cwd": temp.path("repo"), "transcript_path": temp.path("t.jsonl") });
    let answer = TestCall::new(payload)
        .cwd(&temp.path("repo"))
        .env("HOME", &temp.path("home"))
        .env("USERPROFILE", &temp.path("home"))
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
        .now_ms(1_800_000_000_000)
        .run(CHECK)
        .expect("the check runs");
    assert_eq!(answer.refusal, None, "{reply}");
    answer.notes
}

#[test]
fn a_known_kit_bug_with_no_fix_running_is_warned_once() {
    // Sentences the open-fault block leaves alone, as a triage of a gate's refusal reads.
    for (at, reply) in [
        "This gate stopped the call, a known kit bug, and I retried.",
        "This check misfired again: the kit misfire is already known.",
        "It is a kit bug with no fix running.",
    ]
    .into_iter()
    .enumerate()
    {
        let temp = TempDir::new(&format!("known-kit-bug-{at}"));
        assert!(stop(&temp, reply).contains("KIT-D229"), "{reply}");
        assert_eq!(stop(&temp, reply), "", "{reply}");
    }
}

#[test]
fn a_reply_with_no_known_kit_bug_is_left_alone() {
    let temp = TempDir::new("known-kit-bug-none");
    for reply in ["The gate stopped me, and it is not a known kit bug.", "The kit bug is fixed and published.", "The user guide is written."] {
        assert_eq!(stop(&temp, reply), "", "{reply}");
    }
}
