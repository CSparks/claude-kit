//! A label the kit asked for, or one that names a model, is not asked for again in another form (KIT-T2662).

use hook_core::testing::{TempDir, TestCall};
use hook_row_tag::CHECK;
use serde_json::{json, Value};

/// Longer than the end of a transcript that is read first.
const LONG_RESULT: usize = 1_500_000;

struct Session {
    dir: TempDir,
}

impl Session {
    fn new() -> Self {
        let dir = TempDir::new("row-labels");
        dir.write("none.jsonl", "{\"type\":\"user\",\"message\":{\"content\":\"hello\"}}\n");
        let turn = json!({ "type": "assistant", "message": { "model": "claude-opus-5-6", "content": [] } });
        let result = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "content": "x".repeat(LONG_RESULT) }] } });
        dir.write("known.jsonl", &format!("{turn}\n{result}\n"));
        Self { dir }
    }

    /// The description the kit wants for `sent`, which is `sent` itself when it asks for nothing.
    fn wanted(&self, transcript: &str, sent: &str) -> String {
        self.wanted_by("", transcript, sent)
    }

    /// The same for a call of the subagent `agent`, "" for the main thread.
    fn wanted_by(&self, agent: &str, transcript: &str, sent: &str) -> String {
        let mut payload = json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Bash", "transcript_path": self.dir.path(transcript),
            "tool_input": { "command": "npm run dev", "description": sent, "run_in_background": true } });
        if !agent.is_empty() {
            payload["agent_id"] = agent.into();
        }
        let kit = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
        let answer = TestCall::new(payload).kit_root(kit).run(CHECK).unwrap();
        let input = answer.changed_input.map_or(Value::Null, Value::Object);
        input["description"].as_str().unwrap_or(sent).to_string()
    }
}

#[test]
fn the_model_is_known_behind_a_long_tool_result() {
    let session = Session::new();
    assert_eq!(session.wanted("known.jsonl", "Wait once"), "[Opus 5.6] Wait once");
}

/// The payload names the main transcript for a subagent's call too (KIT-T2663).
#[test]
fn the_row_of_a_subagent_carries_its_own_model() {
    let session = Session::new();
    let turn = json!({ "type": "assistant", "message": { "model": "claude-sonnet-5-6", "content": [] } });
    session.dir.write("known/subagents/agent-a1.jsonl", &format!("{turn}\n"));
    assert_eq!(session.wanted_by("a1", "known.jsonl", "Wait once"), "[Sonnet 5.6] Wait once");
    session.dir.write("known/subagents/agent-a2.jsonl", "");
    session.dir.write("known/subagents/agent-a2.meta.json", "{\"model\":\"claude-haiku-4-5\"}");
    assert_eq!(session.wanted_by("a2", "known.jsonl", "Wait once"), "[Haiku 4.5] Wait once", "it has said nothing yet");
    assert_eq!(session.wanted("known.jsonl", "Wait once"), "[Opus 5.6] Wait once");
}

#[test]
fn a_label_that_is_there_stays_when_the_model_is_unknown() {
    let session = Session::new();
    for label in ["[Opus 5.6] Wait once", "[sonnet 4] Wait once", "[model?] Wait once"] {
        assert_eq!(session.wanted("none.jsonl", label), label);
    }
    assert_eq!(session.wanted("none.jsonl", "Wait once"), "[model?] Wait once");
    assert_eq!(session.wanted("none.jsonl", "[draft] Wait once"), "[model?] [draft] Wait once");
}

#[test]
fn what_one_answer_asks_for_the_next_one_takes() {
    let session = Session::new();
    for first in ["none.jsonl", "known.jsonl"] {
        for sent in ["Wait once", "[Opus 5.6] Wait once", "[model?] Wait once", "[draft] Wait once"] {
            let asked = session.wanted(first, sent);
            for then in ["none.jsonl", "known.jsonl"] {
                assert_eq!(session.wanted(then, &asked), asked, "{sent}: {first}, then {then}");
            }
        }
    }
}

#[test]
fn a_label_of_another_model_is_still_corrected() {
    assert_eq!(Session::new().wanted("known.jsonl", "[Sonnet 5.6] Wait once"), "[Opus 5.6] Wait once");
}
