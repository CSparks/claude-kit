//! `claims --done` in quoted text of another command is no call of it; a real call beside another command is (KIT-T2690).

use hook_claims_release_gate::CHECK;
use hook_parity::{run_rust, Side};
use serde_json::json;

fn refused(side: &Side, tool: &str, command: &str) -> bool {
    ["", "subAgent1"].iter().any(|agent| {
        let mut payload = json!({ "session_id": "mention", "cwd": side.repo, "hook_event_name": "PreToolUse",
            "tool_name": tool, "tool_input": { "command": command } });
        if !agent.is_empty() {
            payload["agent_id"] = json!(agent);
        }
        run_rust(CHECK, &payload, side).status == 2
    })
}

#[test]
fn quoted_text_that_names_it_passes() {
    let side = Side::new("mention");
    for (tool, command) in [
        ("Bash", "gate-strictness mark claims-release stopped \"a note (KIT-T1) that says claims --done runs alone\""),
        ("Bash", "gate-strictness mark claims-release stopped 'claims --done `a.rs` && git status'"),
        ("Bash", "cd /d/kit && gate-strictness mark x stopped \"claims --done a.rs\" 2>&1; echo \"claims --done (noted)\""),
        ("Bash", "cap bug \"claims --done a.rs (refused)\" --project claude-kit"),
        ("Bash", "t notes KIT-T1 \"claims --done a.rs (refused)\""),
        ("PowerShell", "gate-strictness mark x stopped \"claims --done a.rs (alone)\""),
    ] {
        assert!(!refused(&side, tool, command), "{tool}: {command}");
    }
}

#[test]
fn a_real_call_is_refused_however_it_is_hidden() {
    let side = Side::new("mention-real");
    for (tool, command) in [
        ("Bash", "gate-strictness mark x stopped \"claims --done a.rs\"; claims --done a.rs"),
        ("Bash", "claims --done a.rs && gate-strictness mark x stopped \"claims --done a.rs\""),
        ("Bash", "'claims' '--done' a.rs; git status"),
        ("Bash", "gate-strictness mark x stopped \"$(claims --done a.rs)\""),
        ("Bash", "gate-strictness mark x stopped \"`claims --done a.rs`\""),
        ("Bash", "bash -c \"claims --done a.rs\"; git status"),
        ("Bash", "/usr/bin/bash.exe -c \"claims --done a.rs\""),
        ("Bash", "ssh here \"claims --done a.rs\""),
        ("Bash", "git log --format='claims --done a.rs' | bash"),
        ("Bash", "git log --format 'claims --done a.rs' |& bash"),
        ("Bash", "git log --format 'claims --done a.rs' | head -1 | sh"),
        ("Bash", "git log --format 'claims --done a.rs' | tee x.sh; sh x.sh"),
        ("Bash", "git log --format 'claims --done a.rs' > x.sh; sh x.sh"),
        ("Bash", "git log --format 'claims --done a.rs' | head -1 > x.sh; sh x.sh"),
        ("Bash", "X='claims --done a.rs'; $X"),
        ("Bash", "find . -name a.rs -exec claims --done {} +"),
        ("Bash", "git status & claims --done a.rs"),
        ("Bash", "gate-strictness mark x stopped \"claims --done a.rs"),
        ("PowerShell", "gate-strictness mark x stopped (claims --done a.rs)"),
        ("PowerShell", "iex \"claims --done a.rs\""),
        // Reserved words and groups.
        ("Bash", "if true; then bash -c \"claims --done a.rs\"; fi"),
        ("Bash", "! bash -c \"claims --done a.rs\""),
        ("Bash", "if true; then echo \"claims --done a.rs\"; fi | bash"),
        ("Bash", "{ echo \"claims --done a.rs\"; } | bash"),
        ("Bash", "(echo \"claims --done a.rs\"; echo x) | bash"),
        ("Bash", "for x in a; do echo \"claims --done a.rs\"; done | sh"),
        // A program that is quoted, given by its path, or not known to only store its arguments.
        ("Bash", "\"/c/Program Files/Git/bin/bash.exe\" -c \"claims --done a.rs\""),
        ("Bash", "'/c/my tools/run' echo \"claims --done a.rs\""),
        ("Bash", "\"echo\" \"claims --done a.rs (x)\""),
        ("Bash", "./gate-strictness mark x stopped \"claims --done a.rs\""),
        ("Bash", "busybox sh -c \"claims --done a.rs\""),
        ("Bash", "gh issue comment 4 --body \"claims --done a.rs\""),
        // Options that run what they are given.
        ("Bash", "git -c alias.x=\"!claims --done a.rs\" x"),
        ("Bash", "git -c \"alias.x=!claims --done a.rs\" commit -m x"),
        ("Bash", "git rebase --exec \"claims --done a.rs (x)\""),
        ("Bash", "git commit --template \"claims --done a.rs (x)\""),
        ("Bash", "printf -v GIT_EDITOR \"claims --done a.rs (x)\"; git commit"),
        ("Bash", "printf -v GIT_EDITOR \"claims --done a.rs (x)\"; git commit -m x"),
        ("Bash", "git commit -m \"claims --done a.rs (x)\""),
        ("Bash", "rem \"claims --done a.rs (x)\""),
        // A control character may end a command.
        ("PowerShell", "echo x\rclaims --done a.rs"),
        ("PowerShell", "echo x\rclaims --release a55dead0 --reason x"),
        ("PowerShell", "echo \"claims --done (x)\"\rclaims --done a.rs"),
        ("PowerShell", "echo \"claims --done (x)\" \u{85}claims --done a.rs"),
        ("Bash", "echo \"claims --done (x)\"\nsh x.sh"),
        // Pipes, substitutions and what a later command could run.
        ("Bash", "gate-strictness mark x stopped \"claims --done (a)\" | tail -3"),
        ("Bash", "echo \"claims --done (a)\" | cat; true | bash"),
        ("Bash", "echo \"claims --done (a)\" || bash"),
        ("Bash", "alias echo=eval; echo \"claims --done a.rs (x)\""),
        ("Bash", "printf -v X \"claims --done a.rs (x)\"; $X"),
        ("Bash", "echo 'a '\"$(claims --done a.rs)\"' b'"),
        ("PowerShell", "echo \"a\u{201d}; claims --done a.rs; echo \u{201c}b c\""),
    ] {
        assert!(refused(&side, tool, command), "{tool}: {command}");
    }
}
