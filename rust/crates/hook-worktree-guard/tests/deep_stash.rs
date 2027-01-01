//! A stash in an agent's work tree is refused however deep in the line it stands. Commands are data and are never run.

use hook_core::testing::{TempDir, TestCall};
use hook_worktree_guard::CHECK;
use kit_shell::lead_command_walk::MAX_NESTING;
use serde_json::json;

#[test]
fn a_stash_is_refused_however_deep_it_stands() {
    let dir = TempDir::new("deep-stash");
    let tree = "repo/.claude/worktrees/agent";
    dir.write(&format!("{tree}/.ai/config.yml"), "ids:\n  key: \"KIT\"\n");
    for (file, text) in [("HEAD", "ref: refs/heads/agent\n"), ("config", "[core]\n\tbare = false\n"), ("objects/info/none", ""), ("refs/heads/.none", "")] {
        dir.write(&format!("{tree}/.git/{file}"), text);
    }
    let refuses = |command: &str| {
        let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } }));
        call.cwd(&dir.path(tree)).run(CHECK).expect("runs").is_refusal()
    };
    for deep in [1, MAX_NESTING, MAX_NESTING + 1, MAX_NESTING * 3] {
        let inside = |command: &str| (1..deep).fold(command.to_string(), |inner, _| format!("echo $({inner})"));
        assert!(refuses(&format!("echo \"$({})\"", inside("git stash"))), "{deep}");
        assert!(!refuses(&format!("echo \"$({})\" stash", inside("git status"))), "{deep}");
    }
}
