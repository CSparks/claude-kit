//! A session that runs hooks is told of the ones that run none (KIT-T2412, KIT-T2414).

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::{wiring, Answer, Event};
use hook_riders::CHECKS;
use serde_json::json;

const NAME: &str = "gates-off-notice";
const MINUTE: i64 = 60_000;
const DAY_MINUTES: i64 = 24 * 60;
const CONFIG: &str = "[plugins.\"claude-kit@claude-kit\"]\nenabled = false\n\
[hooks.state.\"claude-kit@claude-kit:hooks/codex/hooks.json:session_start:0:0\"]\ntrusted_hash = \"a\"\nenabled = false\n\
[hooks.state.\"claude-kit@claude-kit:hooks/codex/hooks.json:stop:0:0\"]\ntrusted_hash = \"b\"\n\
[hooks.state.\"claude-kit@claude-kit:hooks/codex/hooks.json:pre_tool_use:0:0\"]\nenabled = false\n\
[hooks.state.\"other@other:hooks.json:stop:0:0\"]\nenabled = false\n";

/// What the agent of `session` is told at `now` minutes, "" for nothing.
fn told(temp: &TempDir, session: &str, now: i64) -> String {
    answer(temp, session, now).context.unwrap_or_default()
}

fn answer(temp: &TempDir, session: &str, now: i64) -> Answer {
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Bash", "session_id": session, "cwd": temp.path("repo"),
        "tool_input": { "command": "ls" } });
    let call = TestCall::new(payload)
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
        // The record of what a session was told is kept under its home.
        .env("USERPROFILE", &temp.path("home"))
        .env("HOME", &temp.path("home"))
        .env("CLAUDE_HOME", &temp.path("claude"))
        .env("CODEX_HOME", &temp.path("codex"))
        .env("CLAUDE_KIT_REGISTRY", &temp.path("registry.json"))
        .now_ms(TEST_NOW_MS + now * MINUTE);
    let check = CHECKS.iter().find(|check| check.name() == NAME).expect("a listed rider");
    call.run(*check).expect("never a fault")
}

/// The record Claude Code keeps of a running process, prompted `prompted` minutes after the first run.
fn process(temp: &TempDir, session: &str, pid: u32, prompted: i64) {
    let record = json!({ "pid": pid, "sessionId": session, "cwd": temp.path("repo"), "kind": "interactive", "name": session,
        "promptedAt": TEST_NOW_MS + prompted * MINUTE });
    temp.write(&format!("claude/sessions/{session}.json"), &record.to_string());
}

#[test]
fn a_prompted_process_that_sent_nothing_is_named_once() {
    let temp = TempDir::new("gates-off");
    let alive = std::process::id();
    process(&temp, "old-prompt", alive, -1);
    assert_eq!(told(&temp, "served", 0), "");
    assert_eq!(told(&temp, "heard", 0), "");
    process(&temp, "silent", alive, 1);
    process(&temp, "heard", alive, 1);
    process(&temp, "gone", u32::MAX - 1, 1);
    assert_eq!(told(&temp, "served", 2), "", "its event may still be on its way");
    let said = told(&temp, "served", 4);
    assert!(said.starts_with("The kit's checks run in THIS session.") && said.contains("\"silent\""), "{said}");
    assert!(["\"heard\"", "\"gone\"", "\"old-prompt\""].iter().all(|other| !said.contains(other)), "{said}");
    assert_eq!(told(&temp, "served", 5), "", "once");
    assert_eq!(told(&temp, "started-later", 5), "", "once on the machine, not in each new session");
    assert_eq!(told(&temp, "silent", 6), "", "an event of its own clears it");
    assert_eq!(told(&temp, "another", 7), "");
}

#[test]
fn the_maintainer_is_told_too_and_again_the_next_day() {
    let temp = TempDir::new("gates-off");
    assert_eq!(answer(&temp, "served", 0).user_message, None);
    process(&temp, "silent", std::process::id(), 1);
    let said = answer(&temp, "served", 4).user_message.unwrap_or_default();
    assert!(said.starts_with("Kit checks are ON in this session.") && said.contains("\"silent\"") && said.contains("claude --resume"), "{said}");
    assert!(!said.contains("GATES OFF"), "a window whose checks run does not open with that: {said}");
    assert_eq!(answer(&temp, "served", 5).user_message, None);
    assert_eq!(answer(&temp, "started-later", 5).user_message, None);
    assert!(answer(&temp, "served", 4 + DAY_MINUTES).user_message.is_some(), "it still runs no hook");
}

/// A session that loses the module sends nothing more, and its mark is left to grow old.
#[test]
fn the_mark_of_a_session_is_as_old_as_its_last_event() {
    let temp = TempDir::new("gates-off");
    let marked = || std::fs::metadata(temp.path("claude/claude-kit-served/served")).unwrap().modified().unwrap();
    assert_eq!(told(&temp, "served", 0), "");
    let first = marked();
    assert_eq!(told(&temp, "served", 30), "");
    assert_eq!(marked().duration_since(first).unwrap().as_secs(), 30 * 60);
    for tool in ["Bash", "PowerShell", "Edit"] {
        assert!(wiring::hooks_for(Event::PreToolUse, tool).iter().any(|wired| wired.hook == NAME), "before {tool} too: a long call sends nothing");
    }
}

#[test]
fn switched_off_codex_hooks_are_named() {
    let temp = TempDir::new("gates-off");
    assert_eq!(told(&temp, "s1", 0), "");
    temp.write("codex/config.toml", CONFIG);
    let said = told(&temp, "s1", 1);
    assert!(said.contains("switched off: session_start, pre_tool_use."), "{said}");
}

#[test]
fn it_runs_on_the_events_a_codex_with_those_hooks_off_still_sends() {
    for (event, subject) in [(Event::PostToolUse, "Bash"), (Event::PostToolUse, "apply_patch"), (Event::UserPromptSubmit, ""), (Event::SessionStart, "startup")] {
        assert!(wiring::hooks_for(event, subject).iter().any(|wired| wired.hook == NAME), "{event:?} {subject}");
    }
}
