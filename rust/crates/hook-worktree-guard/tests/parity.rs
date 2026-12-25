//! The port against hooks/worktree-guard.mjs, in a repo with a linked work tree.

use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Budget};
use hook_parity::{Pair, Side};
use hook_worktree_guard::CHECK;
use serde_json::json;

const WHO: [&str; 6] = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];

fn seed(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("repo/a.txt", "a\n");
    side.git(&["add", "-A"]);
    side.git(&[&WHO[..], &["commit", "-q", "-m", "start"]].concat());
    side.git(&["worktree", "add", "-q", ".claude/worktrees/agent", "-b", "agent"]);
    side.git(&["worktree", "add", "-q", "../linked", "-b", "linked"]);
}

#[test]
fn the_port_answers_as_the_hook_does() {
    let cases = [
        ("repo", "git stash", 0),
        ("repo", "git status", 0),
        ("repo/.claude/worktrees/agent", "git stash", 2),
        ("linked", "git stash push -m x", 2),
        ("linked", "git stash # [allow-stash: baseline]", 0),
        ("repo", "git -C ../linked stash", 2),
        ("repo/.claude/worktrees/agent", "git commit -m x", 0),
        ("repo/.claude/worktrees/agent", "git -C ../../.. commit -m x", 0),
    ];
    let mut pair = Pair::new(seed);
    let mut warned = 0;
    for (folder, command, status) in cases {
        // Both ways start in the payload's folder, as a session's hooks do.
        for side in &mut pair.sides {
            side.repo = format!("{}/{folder}", side.dir);
        }
        let report = pair.compare(CHECK, |side| {
            json!({
                "hook_event_name": "PreToolUse", "session_id": "S1", "cwd": side.repo, "tool_name": "Bash",
                "tool_input": { "command": command },
            })
        });
        assert_eq!(report.javascript.status, status, "{folder} {command}: {}", report.javascript.stderr);
        warned += usize::from(report.javascript.stderr.contains("WARNING: mutating"));
        if status == 0 {
            report.assert_passes();
            continue;
        }
        // The refusal differs on purpose in what it advises: the JavaScript names a command the destructive gate refuses.
        assert_eq!(report.rust.status, status, "{folder} {command}: {}", report.rust.stderr);
        let said = &report.rust.stderr;
        assert!(said.contains("KIT-T233") && said.contains("git commit -am \"wip: baseline [no-log: baseline]\""), "{said}");
        assert!(!said.contains("git checkout"), "{said}");
    }
    assert!(warned > 0, "a drifted commit is warned of");
}

#[test]
fn a_command_without_stash_outside_an_agent_tree_is_left_at_once() {
    let dir = TempDir::new("worktree-guard");
    for command in ["ls -la", "git status", "git commit -m x", "cargo build", "echo stash"] {
        let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } }))
            .cwd(&dir.path(""));
        assert_eq!(call.assert_within(CHECK, Budget::ORDINARY).expect("runs"), Answer::pass(), "{command}");
    }
}
