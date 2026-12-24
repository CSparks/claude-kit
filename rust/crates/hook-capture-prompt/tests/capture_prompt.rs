//! What the hook keeps, and the comparison with the JavaScript. The JavaScript hook has no test file of its own.

use hook_capture_prompt::CHECK;
use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::Answer;
use hook_parity::{check_cases, Side};
use serde_json::{json, Value};

fn prompt(text: Value) -> Value {
    json!({ "hook_event_name": "UserPromptSubmit", "prompt": text })
}

/// The files the turn state holds after one prompt in a folder with `marker`.
fn kept(marker: &str, text: Value) -> Vec<String> {
    let repo = TempDir::new("capture-repo");
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    if !marker.is_empty() {
        repo.write(marker, "key: KIT\n");
    }
    let state = TempDir::new("capture-state");
    let answer = TestCall::new(prompt(text))
        .cwd(&repo.path(""))
        .env("CLAUDE_KIT_TURN_STATE", &state.path(""))
        .run(CHECK)
        .expect("never a fault");
    assert_eq!(answer, Answer::pass());
    std::fs::read_dir(state.path(""))
        .expect("state folder")
        .flatten()
        .map(|entry| std::fs::read_to_string(entry.path()).expect("state file"))
        .collect()
}

#[test]
fn the_prompt_of_an_adopted_repo_is_kept() {
    let expected = format!("{{\"prompt\":\"  add a thing \",\"ts\":{TEST_NOW_MS}}}\n");
    assert_eq!(kept(".ai/config.yml", json!("  add a thing ")), [expected]);
}

#[test]
fn nothing_is_kept_without_a_prompt_or_an_adopted_repo() {
    assert!(kept("", json!("add a thing")).is_empty());
    assert!(kept(".ai/config.yml", json!(" \t\n")).is_empty());
    assert!(kept(".ai/config.yml", json!(7)).is_empty());
}

#[test]
fn it_answers_as_the_javascript_does() {
    let adopted = |side: &Side| side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let cases = [
        prompt(json!("please add \"a\" thing\n\u{2028}ü ")),
        prompt(json!("")),
        prompt(json!("   ")),
        prompt(json!(12)),
        json!({ "hook_event_name": "UserPromptSubmit" }),
    ];
    check_cases(CHECK, adopted, &cases);
    check_cases(CHECK, |side| std::fs::remove_dir_all(format!("{}/.ai", side.repo)).expect("unadopted"), &cases[..1]);
}
