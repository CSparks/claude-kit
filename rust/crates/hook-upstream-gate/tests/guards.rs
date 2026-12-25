//! Where the port is stricter or louder than the JavaScript: a move into another repo, a git that fails, a check past
//! its limit, and the reminder of a cleared submission. No command here is run.

use hook_parity::Side;
use hook_upstream_gate::CHECK;
use serde_json::json;

const NO: &str = "[upstream-policy-read: CONTRIBUTING.md; ai-allowed: no]";

/// An own repo at `repo` and beside it a fork checkout `bevy` with the upstream remote.
fn beside() -> Side {
    let side = Side::new("guards");
    side.git(&["init", "-q", "-b", "main", "../bevy"]);
    side.git(&["-C", "../bevy", "remote", "add", "upstream", "https://github.com/bevyengine/bevy.git"]);
    side.git(&["remote", "add", "origin", "https://github.com/CSparks/mine.git"]);
    side
}

fn call(side: &Side, tool: &str, command: &str) -> hook_core::testing::TestCall {
    let payload = json!({ "session_id": "guards", "cwd": side.repo, "hook_event_name": "PreToolUse", "tool_name": tool,
        "tool_input": { "command": command } });
    let mut call = hook_core::testing::TestCall::new(payload).cwd(&side.repo);
    for (name, value) in side.env.iter() {
        call = call.env(name, value);
    }
    call
}

/// The refusal, "" for a pass. A loaded machine can put git past the gate's own limit, so such a run is made again.
fn refusal(side: &Side, tool: &str, command: &str) -> String {
    let mut text = String::new();
    for _ in 0..5 {
        text = call(side, tool, command).run(CHECK).expect("answered").refusal.unwrap_or_default();
        if !text.contains(" ran past ") {
            break;
        }
    }
    text
}

#[test]
fn a_push_is_judged_in_the_repo_the_line_moves_to() {
    let side = beside();
    for (tool, command) in [
        ("Bash", "(cd ../bevy && git push upstream main)"),
        ("Bash", "cd ../bevy || git push upstream main"),
        ("Bash", "pushd ../bevy && git push upstream main"),
        ("PowerShell", "Set-Location ..\\bevy; git push upstream main"),
    ] {
        let text = refusal(&side, tool, command);
        assert!(text.contains("to bevyengine/bevy"), "{command}: {text}");
    }
    assert_eq!(refusal(&side, "Bash", "(cd ../bevy && git status) && git push origin main"), "");
}

#[test]
fn a_git_that_fails_refuses_the_submission() {
    let side = beside();
    side.write("repo/.git/config", "[remote\n");
    for command in ["git push upstream main", "gh pr create --repo bevyengine/bevy --title t"] {
        let text = call(&side, "Bash", command).run(CHECK).expect("answered").refusal.unwrap_or_default();
        assert!(text.contains("could not be checked") && text.contains("git remote -v failed"), "{command}: {text}");
    }
}

#[test]
fn past_the_limit_a_submission_is_refused_and_nothing_else() {
    let side = beside();
    let at_limit = |command: &str| {
        CHECK.at_limit(&call(&side, "Bash", command).build()).is_refusal()
    };
    assert!(at_limit("git push upstream main") && at_limit("cd x && gh pr create --title t"));
    assert!(!at_limit("ls -la") && !at_limit("git commit -m \"then push it\""));
}

#[test]
fn a_cleared_submission_reminds_the_agent() {
    let side = beside();
    let command = format!("gh issue create --repo bevyengine/bevy -t t  # {NO}");
    let answer = call(&side, "Bash", &command).run(CHECK).expect("answered");
    assert_eq!(answer.refusal, None);
    assert!(answer.context.as_deref().is_some_and(|c| c.contains("the maintainer's own words")), "{answer:?}");
}
