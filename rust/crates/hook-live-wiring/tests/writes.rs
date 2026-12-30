//! Writes of the wiring every running session reads, in a checkout of the test's own.

use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_live_wiring::{CHECK, PROVED};
use serde_json::{json, Value};

const MODULE: &str = "{ \"modules\": [\"./service-module/module.js\"] }\n";
const LINES: &str = "{ \"hooks\": { \"PreToolUse\": [] } }\n";

fn checkout() -> TempDir {
    let dir = TempDir::new("live-wiring");
    dir.write("kit/.claude-plugin/marketplace.json", "{}");
    dir.write("kit/hooks/hooks.json", MODULE);
    let kit = dir.path("kit");
    for args in [&["init", "-q"][..], &["add", "-A"], &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]] {
        assert!(Command::new("git").arg("-C").arg(&kit).args(args).status().unwrap().success());
    }
    dir
}

fn refused(dir: &TempDir, tool: &str, input: Value) -> bool {
    let payload = json!({ "session_id": "s", "cwd": dir.path("kit"), "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input });
    let refusal = TestCall::new(payload).run(CHECK).expect("answered").refusal;
    assert!(refusal.as_ref().is_none_or(|text| text.contains("BLOCKED") && text.contains("claude_trial")));
    refusal.is_some()
}

fn write(dir: &TempDir, file: &str, content: &str) -> bool {
    refused(dir, "Write", json!({ "file_path": file, "content": content }))
}

#[test]
fn an_unproved_wiring_is_refused_by_either_tool_and_a_proved_one_passes() {
    let dir = checkout();
    let live = dir.path("kit/hooks/hooks.json");
    assert!(write(&dir, &live, LINES) && write(&dir, "hooks/hooks.json", LINES) && write(&dir, &live, "{ not json"));
    assert!(refused(&dir, "Edit", json!({ "file_path": live, "old_string": "\"modules\"", "new_string": "\"removed\"" })));
    dir.write(&format!("kit/{PROVED}"), &LINES.replace(' ', "  "));
    assert!(!write(&dir, &live, LINES), "the same wiring in another layout");
    assert!(write(&dir, &live, "{ \"hooks\": {} }"), "the proof is of that wiring alone");
}

#[test]
fn a_shell_command_that_names_it_may_only_read_it() {
    let dir = checkout();
    let shell = |tool: &str, command: &str| refused(&dir, tool, json!({ "command": command }));
    for command in [
        "echo '{}' > hooks/hooks.json",
        "cd hooks && cp /tmp/new.json hooks.json",
        "sed -i s/modules/off/ hooks/hooks.json",
        "python - <<'E'\nopen('hooks/hooks.json','w').write('{}')\nE",
        "git checkout abc123 -- hooks/hooks.json",
        "rm hooks/hooks.json",
    ] {
        assert!(shell("Bash", command), "{command}");
    }
    assert!(shell("PowerShell", "Set-Content hooks\\hooks.json '{}'"));
    for command in [
        "cat hooks/hooks.json",
        "git diff hooks/hooks.json && git add hooks/hooks.json",
        "cp hooks/hooks.json /tmp/kept.txt",
        "git commit -m 'hooks.json loads the module'",
        "cp /tmp/new.json hooks/codex/hooks.json",
        "ls",
    ] {
        assert!(!shell("Bash", command), "{command}");
    }
}

#[test]
fn from_another_folder_it_is_known_by_the_checkouts_path() {
    let other = TempDir::new("live-wiring-away");
    other.write("kit/a.txt", "");
    assert!(Command::new("git").args(["init", "-q", &other.path("kit")]).status().unwrap().success());
    let shell = |command: &str| refused(&other, "Bash", json!({ "command": command }));
    assert!(shell("cp new.json D:/dev/claude-kit/hooks/hooks.json"));
    assert!(!shell("cp new.json hooks/hooks.json"), "the file of another project");
}

#[test]
fn the_way_back_to_the_committed_text_is_open() {
    let dir = checkout();
    let live = dir.write("kit/hooks/hooks.json", LINES);
    assert!(!write(&dir, &live, MODULE));
}

#[test]
fn a_hooks_file_that_no_session_reads_is_written_freely() {
    let dir = checkout();
    assert!(!write(&dir, &dir.path("kit/hooks/codex/hooks.json"), LINES) && !write(&dir, &dir.path("kit/copy/hooks/hooks.json"), LINES));
    let other = TempDir::new("live-wiring-other");
    other.write("kit/hooks/hooks.json", MODULE);
    assert!(Command::new("git").args(["init", "-q", &other.path("kit")]).status().unwrap().success());
    assert!(!write(&other, &other.path("kit/hooks/hooks.json"), LINES), "nothing is installed from there");
}
