use hook_core::testing::TestCall;
use serde_json::json;

use super::{writes_registry, CHECK};

const FILE: &str = "C:/Users/a b/.claude/claude-kit-projects.json";

fn call(tool: &str, input: serde_json::Value) -> TestCall {
    TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input }))
}

#[test]
fn a_command_that_writes_the_named_file_is_refused() {
    for command in [
        format!("echo {{}} > \"{FILE}\""),
        format!("cat x.json | tee \"{FILE}\""),
        format!("cp x.json '{FILE}'"),
        "rm ~/.claude/claude-kit-projects.json".to_string(),
        "cd ~/.claude && sed -i s/a/b/ claude-kit-projects.json".to_string(),
        "node -e \"require('fs').writeFileSync('claude-kit-projects.json', '')\"".to_string(),
        "f=~/.claude/claude-kit-projects.json; echo x > $f".to_string(),
        "cat a >> ~/.claude/claude-kit-projects.json".to_string(),
    ] {
        assert!(writes_registry(&command, "bash"), "{command}");
    }
}

#[test]
fn a_plain_read_and_other_text_of_the_same_shape_pass() {
    for command in [
        format!("cat \"{FILE}\""),
        format!("cat \"{FILE}\" | jq .projects"),
        format!("jq . \"{FILE}\" > out.json"),
        "sed -n 1,5p ~/.claude/claude-kit-projects.json".to_string(),
        "q code claude-kit-projects.json".to_string(),
        "git commit -m \"read claude-kit-projects.json once\" -- a.rs".to_string(),
        "rm a.json".to_string(),
    ] {
        assert!(!writes_registry(&command, "bash"), "{command}");
    }
}

#[test]
fn the_edit_tools_are_judged_by_the_file_name() {
    assert!(call("Write", json!({ "file_path": FILE, "content": "" })).run(CHECK).expect("verdict").is_refusal());
    assert!(!call("Write", json!({ "file_path": "a.json", "content": "claude-kit-projects.json" })).run(CHECK).expect("verdict").is_refusal());
}

#[test]
fn an_ordinary_command_passes_within_its_budget_and_starts_nothing() {
    let answer = call("Bash", json!({ "command": "git status" })).assert_within(CHECK, CHECK.budget()).expect("verdict");
    assert!(!answer.is_refusal());
}
