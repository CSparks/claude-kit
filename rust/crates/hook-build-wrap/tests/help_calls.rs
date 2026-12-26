//! Asking `builds` for help needs no build prefix; a refused script help call names the way to read its rules
//! (KIT-T2359, KIT-T2377). The port alone.

use hook_build_wrap::CHECK;
use hook_core::testing::{TempDir, TestCall};
use serde_json::json;

fn refusal(temp: &TempDir, command: &str) -> Option<String> {
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "s", "cwd": temp.path("repo"),
        "tool_input": { "command": command } });
    TestCall::new(payload).cwd(&temp.path("repo")).run(CHECK).expect("the check runs").refusal
}

#[test]
fn builds_asked_for_help_passes_and_a_wait_still_names_its_writer() {
    let temp = TempDir::new("help-calls");
    temp.write("repo/.ai/config.yml", "");
    for command in ["builds --wait --help; ls", "builds --run -h"] {
        assert_eq!(refusal(&temp, command), None, "{command}");
    }
    assert!(refusal(&temp, "builds --wait src/a.rs").is_some());
}

#[test]
fn a_script_that_builds_refused_under_help_names_the_read_tool() {
    let temp = TempDir::new("help-script");
    temp.write("repo/.ai/config.yml", "");
    temp.write("repo/check.sh", "#!/bin/sh\ncargo test\n");
    let why = refusal(&temp, "bash check.sh --help").expect("still refused");
    assert!(why.contains("Read tool"), "{why}");
    assert!(!refusal(&temp, "cargo build --help").expect("cargo as before").contains("Read tool"));
}
