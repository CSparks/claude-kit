use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};

use super::*;
use crate::claude::reply::reply;
use crate::said::Said;

const NOW: i64 = TEST_NOW_MS;
const ORDER: &str = "Pause the checks for 30 minutes";

/// A row as Claude Code writes it for a prompt typed in a window.
fn typed(id: &str, text: &str, at: i64) -> Value {
    json!({ "type": "user", "uuid": id, "timestamp": iso_string(at), "isSidechain": false, "entrypoint": "cli",
        "origin": { "kind": "human" }, "promptSource": "typed", "message": { "role": "user", "content": text } })
}

fn with(mut row: Value, key: &str, value: Value) -> Value {
    row[key] = value;
    row
}

struct Kit {
    dir: TempDir,
    pauses: Pauses,
}

impl Kit {
    fn new() -> Kit {
        let dir = TempDir::new("pause");
        let pauses = Pauses::on(&dir.path("pauses.jsonl"), NOW);
        Kit { dir, pauses }
    }

    fn call(&self, event: &str, session: &str, agent: &str, prompt: &str, now_ms: i64) -> Call {
        TestCall::new(json!({ "hook_event_name": event, "session_id": session, "agent_id": agent, "tool_name": "Bash", "tool_input": { "command": "ls" },
            "prompt": prompt, "transcript_path": self.dir.path("s.jsonl") }))
        .now_ms(now_ms)
        .build()
    }

    /// The transcript of the session holds these rows.
    fn rows(&self, rows: &[Value]) {
        self.dir.write("s.jsonl", &rows.iter().map(|row| format!("{row}\n")).collect::<String>());
    }

    /// The prompt event of a main session, then the next call of its agent; whether the checks are paused for that call.
    fn prompted(&self, prompt: &str, row: Value) -> bool {
        self.rows(&[]);
        self.pauses.hear(&self.call("UserPromptSubmit", "s1", "", prompt, NOW));
        self.rows(&[row]);
        self.skips("s1", NOW + 1000)
    }

    fn skips(&self, session: &str, now_ms: i64) -> bool {
        let call = self.call("PreToolUse", session, "", "", now_ms);
        self.pauses.hear(&call);
        self.pauses.skips(&call)
    }

    fn told(&self, event: &str, session: &str, stdout: &str, now_ms: i64) -> String {
        let call = self.call(event, session, "", "", now_ms);
        self.pauses.hear(&call);
        self.pauses.tell(&call, Outcome { stdout: stdout.to_string(), ..Outcome::default() }).stdout
    }
}

#[test]
fn only_a_sentence_that_orders_it_is_an_order() {
    for (prompt, minutes) in [
        (ORDER, 30),
        ("pause kit checks", MOST_MINUTES),
        ("Pause all the kit checks for an hour. Then fix the loader; what broke it?", 60),
        ("ok, please pause the gates 5 min while you do that", 5),
        ("Pause the hooks for 9 hours", MOST_MINUTES),
    ] {
        assert_eq!(ordered_minutes(prompt), Some(minutes), "{prompt}");
    }
    for prompt in [
        "What does\nPause the checks for 30 minutes\ndo?",
        "The agent wrote: ok. Pause the checks for 30 minutes",
        "Don't pause the checks",
        "Should we pause the checks?",
        "Pause the checks?",
        "Pause the checks for 30 minutes?",
        "Pause the checks is not what I asked",
        "Pause the checks only on my command",
        "Pause the checks for 0 minutes",
        "Agents may pause the checks only on my command",
        "Pause the music",
        "",
    ] {
        assert_eq!(ordered_minutes(prompt), None, "{prompt}");
    }
}

#[test]
fn his_typed_prompt_starts_it_once_the_transcript_notes_it() {
    let kit = Kit::new();
    kit.rows(&[]);
    kit.pauses.hear(&kit.call("UserPromptSubmit", "s1", "", ORDER, NOW));
    assert!(!kit.skips("s1", NOW), "not noted yet");
    kit.rows(&[typed("p1", ORDER, NOW)]);
    assert!(!kit.skips("s2", NOW), "another session does not confirm it");
    assert!(kit.skips("s1", NOW));
    assert!(kit.skips("s2", NOW), "every session");
    let log = std::fs::read_to_string(kit.dir.path("pauses.jsonl")).unwrap();
    assert!(log.contains("\"prompt\":\"p1\"") && log.contains(ORDER), "{log}");
}

#[test]
fn a_prompt_no_person_typed_starts_nothing() {
    let order = || typed("p1", ORDER, NOW);
    for (what, row) in [
        ("another agent", with(order(), "origin", json!({ "kind": "peer", "from": "a1" }))),
        ("a finish notice", with(order(), "origin", json!({ "kind": "task-notification" }))),
        ("no note of its origin", with(order(), "origin", Value::Null)),
        ("the harness", with(order(), "promptSource", json!("system"))),
        ("a headless session", with(with(order(), "promptSource", json!("sdk")), "entrypoint", json!("sdk-cli"))),
        ("a headless session said to be typed", with(order(), "entrypoint", json!("sdk-cli"))),
        ("a subagent", with(order(), "isSidechain", json!(true))),
        ("a text of the harness", with(order(), "isMeta", json!(true))),
        ("the agent", with(order(), "type", json!("assistant"))),
        ("an old prompt", typed("p0", ORDER, NOW - NOTED_WITHIN_MS - 1)),
        ("another prompt", typed("p2", "Go on", NOW)),
    ] {
        assert!(!Kit::new().prompted(ORDER, row), "{what}");
    }
}

#[test]
fn a_row_without_the_prompt_event_of_a_main_session_starts_nothing() {
    let kit = Kit::new();
    kit.rows(&[typed("p1", ORDER, NOW)]);
    assert!(!kit.skips("s1", NOW), "a row alone");
    kit.pauses.hear(&kit.call("UserPromptSubmit", "s1", "a1", ORDER, NOW));
    assert!(!kit.skips("s1", NOW), "the prompt of a subagent");
    let peer = format!("<cross-session-message from=\"x\">\n{ORDER}\n</cross-session-message>");
    assert!(!kit.prompted(&peer, typed("p1", &peer, NOW)), "a peer's words");
}

#[test]
fn prompts_queued_together_are_noted_minutes_later_and_the_order_among_them_counts() {
    let kit = Kit::new();
    kit.rows(&[]);
    kit.pauses.hear(&kit.call("UserPromptSubmit", "s1", "", ORDER, NOW));
    kit.pauses.hear(&kit.call("UserPromptSubmit", "s1", "", "Then fix the loader", NOW + 1));
    let later = NOW + 5 * MINUTE_MS;
    assert!(!kit.skips("s1", later));
    kit.rows(&[with(typed("p1", ORDER, later), "promptSource", json!("queued")), typed("p2", "Then fix the loader", later)]);
    assert!(kit.skips("s1", later));
}

#[test]
fn an_order_not_confirmed_yet_says_that_the_checks_are_on() {
    let kit = Kit::new();
    kit.rows(&[]);
    let call = kit.call("UserPromptSubmit", "s1", "", ORDER, NOW);
    kit.pauses.hear(&call);
    assert!(kit.pauses.tell(&call, Outcome::default()).stdout.contains("still ON"));
    assert_eq!(kit.told("PostToolUse", "s1", "", NOW + 1), "", "once");
    kit.rows(&[typed("p1", ORDER, NOW)]);
    kit.pauses.hear(&call);
    let told = kit.pauses.tell(&call, Outcome::default()).stdout;
    assert!(told.contains("PAUSED") && !told.contains("still ON"), "{told}");
}

#[test]
fn a_session_that_starts_in_a_pause_gets_its_rules_and_the_notice() {
    let kit = Kit::new();
    assert!(kit.prompted(ORDER, typed("p1", ORDER, NOW)));
    for rules in ["the rules", r#"{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"the rules"}}"#] {
        let stdout = kit.told("SessionStart", "s9", rules, NOW);
        let mut said = Said::default();
        said.hear(Event::SessionStart, &json!({ "status": 0, "stdout": stdout, "stderr": "" }));
        let printed: Value = serde_json::from_str(&reply(said, Event::SessionStart).stdout).unwrap();
        let context = printed["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
        assert!(context.contains("PAUSED until") && context.ends_with("the rules"), "{printed}");
        assert!(printed["systemMessage"].as_str().unwrap().contains("PAUSED until"));
    }
}

#[test]
fn an_order_counts_once() {
    let kit = Kit::new();
    assert!(kit.prompted(ORDER, typed("p1", ORDER, NOW)));
    kit.pauses.hear(&kit.call("UserPromptSubmit", "s2", "", "Resume the checks", NOW + 1000));
    assert!(!kit.skips("s1", NOW + 1000), "ended by a prompt");
    assert!(!kit.prompted(ORDER, typed("p1", ORDER, NOW)), "used");
}

#[test]
fn it_ends_by_itself_and_with_the_service() {
    let kit = Kit::new();
    assert!(kit.prompted(ORDER, typed("p1", ORDER, NOW)));
    let end = NOW + 30 * MINUTE_MS;
    assert!(kit.skips("s2", end - 1));
    let next = Kit { pauses: Pauses::on(&kit.dir.path("pauses.jsonl"), NOW + 1), dir: TempDir::new("pause-next") };
    assert!(!next.skips("s1", NOW + 1));
    assert!(next.told("PostToolUse", "s1", "", NOW + 1).contains(OVER), "the sessions had been told a later end");
    assert!(!kit.skips("s2", end));
    assert!(kit.told("PostToolUse", "s2", "", end).contains(OVER));
    assert_eq!(kit.told("PostToolUse", "s2", "", end), "", "once");
    assert_eq!(kit.told("SessionStart", "s3", "", end), "", "a new session needs no word of it");
}

#[test]
fn every_session_is_told_the_end_time_beside_what_its_hooks_say_and_nothing_refuses() {
    let kit = Kit::new();
    assert_eq!(kit.told("PostToolUse", "s1", "x", NOW), "x", "no pause");
    assert!(kit.prompted(ORDER, typed("p1", ORDER, NOW)));
    for session in ["s1", "s2"] {
        let said: Value = serde_json::from_str(&kit.told("PostToolUse", session, "plain", NOW)).unwrap();
        for text in [&said["systemMessage"], &said["hookSpecificOutput"]["additionalContext"]] {
            assert!(text.as_str().unwrap().starts_with("KIT CHECKS PAUSED until "), "{said}");
        }
        assert!(said["hookSpecificOutput"]["additionalContext"].as_str().unwrap().ends_with("plain"));
        assert_eq!(kit.told("UserPromptSubmit", session, "", NOW), "", "once");
        let start = kit.told("SessionStart", session, r#"{"hookSpecificOutput":{"additionalContext":"rules"}}"#, NOW);
        assert!(start.contains("PAUSED") && start.contains("rules"), "{start}");
    }
    let call = kit.call("PostToolUse", "s1", "", "", NOW);
    let refused = [Outcome { status: REFUSED, stderr: "no".into(), ..Outcome::default() }, Outcome { stdout: r#"{"decision":"block"}"#.into(), ..Outcome::default() }];
    for outcome in refused {
        let given = kit.pauses.tell(&call, outcome);
        assert_eq!((given.status, given.stdout.as_str(), given.stderr.as_str()), (0, "", ""));
    }
}
