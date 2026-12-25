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
fn a_read_behind_a_word_of_the_shell_passes_and_a_write_there_does_not() {
    let r = "~/.claude/claude-kit-projects.json";
    for command in [
        format!("if [ -f {r} ]; then cat {r}; fi"),
        format!("while ! test -f {r}; do sleep 1; done"),
        format!("time cat {r}"),
        format!("(cat {r})"),
        format!("KEY=1 cat {r}"),
        format!("cp {r} /tmp/x"),
        format!("cp -p {r} backup.json"),
        format!("diff {r} other.json"),
        format!("cmp {r} other.json"),
        format!("file {r}"),
        format!("python -m json.tool {r}"),
    ] {
        assert!(!writes_registry(&command, "bash"), "refused: {command}");
    }
    for command in [
        format!("if [ -f {r} ]; then rm {r}; fi"),
        format!("(rm {r})"),
        format!("time cp x.json {r}"),
        format!("cp a.json b.json {r}"),
        format!("cp -t ~/.claude x/claude-kit-projects.json"),
        format!("cp {r} {r}"),
        format!("cp {r}"),
        format!("python -m json.tool x.json {r}"),
        format!("python -c \"open('claude-kit-projects.json','w')\""),
        format!("F={r} rm x"),
    ] {
        assert!(writes_registry(&command, "bash"), "passed: {command}");
    }
    for (command, writes) in [
        (format!("$r = Get-Content {r} | ConvertFrom-Json"), false),
        (format!("$r=Get-Content {r}"), false),
        (format!("Copy-Item {r} C:\\tmp\\x.json"), false),
        (format!("$r = '{r}'; Set-Content $r '{{}}'"), true),
        (format!("$r = Remove-Item {r}"), true),
        (format!("Copy-Item x.json {r}"), true),
        (format!("Copy-Item -Destination {r} x.json"), true),
    ] {
        assert_eq!(writes_registry(&command, "powershell"), writes, "{command}");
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
