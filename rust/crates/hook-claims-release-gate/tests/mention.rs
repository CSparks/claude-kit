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
        ("Bash", "export PATH=\"/c/x:$PATH\"; cd /d/kit && gate-strictness mark x stopped \"claims --done a.rs\" 2>&1 | tail -3"),
        ("Bash", "gh issue comment 4 --body \"send claims --done a.rs alone\"; git status"),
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
    ] {
        assert!(refused(&side, tool, command), "{tool}: {command}");
    }
}
