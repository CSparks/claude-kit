//! Writes the JavaScript passes: inside a command another command runs, through git, and in a cluster of sed options.
//! No command here is run.

use hook_core::testing::TestCall;
use hook_registry_guard::CHECK;
use serde_json::json;

const FILE: &str = "~/.claude/claude-kit-projects.json";

fn refused(command: &str) -> bool {
    let payload = json!({ "session_id": "writes", "cwd": "/w", "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": { "command": command } });
    TestCall::new(payload).run(CHECK).expect("answered").refusal.is_some()
}

#[test]
fn a_git_command_that_writes_the_file_is_refused() {
    for command in [
        format!("git mv a.json {FILE}"),
        format!("git checkout -- {FILE}"),
        format!("git -C ~/.claude restore claude-kit-projects.json"),
        format!("git rm {FILE}"),
        format!("git config -f {FILE} a.b c"),
        format!("git diff --output={FILE}"),
    ] {
        assert!(refused(&command), "{command}");
    }
    for command in [
        format!("git log -- {FILE}"),
        format!("git diff {FILE}"),
        "git commit -m \"read claude-kit-projects.json once\"".to_string(),
        "git add docs/claude-kit-projects.json".to_string(),
    ] {
        assert!(!refused(&command), "{command}");
    }
}

#[test]
fn the_text_builds_runs_is_judged_as_a_command() {
    for command in [
        format!("builds --run \"cp x.json {FILE}\""),
        format!("builds --run=\"echo x > {FILE}\" --timeout 10"),
        format!("builds --run \"cargo check\" --out {FILE}"),
    ] {
        assert!(refused(&command), "{command}");
    }
    let read = format!("builds --run \"cat {FILE}\" --out target/r.txt");
    assert!(!refused(&read), "{read}");
}

#[test]
fn sed_in_place_is_seen_in_a_cluster_of_options() {
    for command in [format!("sed -ni s/a/b/p {FILE}"), format!("sed -Ei s/a/b/ {FILE}")] {
        assert!(refused(&command), "{command}");
    }
    let read = format!("sed -n -e 1,3p {FILE}");
    assert!(!refused(&read), "{read}");
}
