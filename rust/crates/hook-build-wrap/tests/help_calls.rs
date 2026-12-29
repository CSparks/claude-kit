//! Asking `builds` for help needs no build prefix; a refused script help call names the way to read its rules
//! (KIT-T2359, KIT-T2377). The port alone.

use hook_build_wrap::CHECK;
use hook_core::testing::{TempDir, TestCall};
use serde_json::json;

fn refusal(temp: &TempDir, command: &str) -> Option<String> {
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "s", "cwd": temp.path("repo"),
        "tool_input": { "command": command } });
    TestCall::new(payload).cwd(&temp.path("repo")).env("CLAUDE_KIT_RUNTIME", &temp.path("runtime")).run(CHECK).expect("the check runs").refusal
}

/// The notes of the calls let through, each as written.
fn notes(temp: &TempDir) -> Vec<String> {
    let found = std::fs::read_dir(temp.path("runtime/writer-notes")).into_iter().flatten().flatten();
    found.map(|note| std::fs::read_to_string(note.path()).expect("a note")).collect()
}

#[test]
fn builds_asked_for_help_passes_with_nothing_noted() {
    let temp = TempDir::new("help-calls");
    temp.write("repo/.ai/config.yml", "");
    for command in ["builds --wait --help; ls", "builds --run -h"] {
        assert_eq!(refusal(&temp, command), None, "{command}");
    }
    assert_eq!(notes(&temp), Vec::<String>::new());
}

#[test]
fn a_builds_call_passes_with_its_sender_noted() {
    let temp = TempDir::new("noted");
    temp.write("repo/.ai/config.yml", "");
    assert_eq!(refusal(&temp, "builds --run \"npm run publish:runtime\" --out target/p.txt"), None);
    let found = notes(&temp);
    assert!(found.len() == 1 && found[0].contains("\"writer\":\"s|") && found[0].contains("publish:runtime"), "{found:?}");
    // A cancel names its session the same way (KIT-T2529).
    assert_eq!(refusal(&temp, "builds --cancel run-1"), None);
    assert!(notes(&temp).iter().any(|note| note.contains("--cancel run-1")), "{:?}", notes(&temp));
}

#[test]
fn a_call_the_writer_alone_would_not_let_through_is_refused() {
    let temp = TempDir::new("unnoted");
    temp.write("repo/.ai/config.yml", "");
    temp.write("repo/check.sh", "#!/bin/sh\ncargo test\n");
    for command in ["cargo check", "cargo build && builds --wait src/a.rs", "bash check.sh && builds --wait src/a.rs"] {
        assert!(refusal(&temp, command).is_some(), "{command}");
    }
    assert_eq!(notes(&temp), Vec::<String>::new());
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
