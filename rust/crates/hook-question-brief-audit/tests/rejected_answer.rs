//! An answer that rejects its question is named as no ruling right after the call (KIT-T2519).

use hook_parity::{run_rust, Side};
use hook_question_brief_audit::CHECK;
use serde_json::{json, Value};

const QUESTION: &str = "Which songs get the new playing?";
const MUDDLED: &str = "Neither description here makes any fucking sense. Use it right fuckign now wherever it makes fucking sense.";

fn told(event: &str, response: Value) -> String {
    let side = Side::new("rs");
    let payload = json!({ "hook_event_name": event, "session_id": "muddled", "cwd": side.repo, "transcript_path": "", "tool_name": "AskUserQuestion",
        "tool_use_id": "toolu_1", "tool_input": { "questions": [{ "header": "Songs", "question": QUESTION, "options": [] }] }, "tool_response": response });
    let outcome = run_rust(CHECK, &payload, &side);
    assert_eq!(outcome.status, 0, "an advisory never blocks");
    outcome.stdout
}

fn answered(answer: &str) -> Value {
    json!({ "answers": { QUESTION: answer }, "annotations": {} })
}

#[test]
fn a_rejecting_answer_is_named_and_a_ruling_one_is_not() {
    let said = told("PostToolUse", answered(MUDDLED));
    assert!(said.contains("NOT A RULING") && said.contains(QUESTION) && said.contains("Neither description"), "{said}");
    assert_eq!(told("PostToolUse", answered("Use it wherever it makes sense.")), "");
}

#[test]
fn a_response_of_another_shape_says_nothing() {
    for response in [Value::Null, json!("text"), json!({ "answers": [MUDDLED] }), json!({ "answers": { QUESTION: 3 } })] {
        assert_eq!(told("PostToolUse", response), "");
    }
}
