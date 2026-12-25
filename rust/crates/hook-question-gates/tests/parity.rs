//! The port against the JavaScript on one questionnaire call each: every gate's refusal, the single consolidated text,
//! and an advisory pass.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_core::testing::TestCall;
use hook_parity::Side;
use hook_question_gates::CHECK;
use serde_json::{json, Value};
use stop_fixture::{assistant, hydrate, rider, user};

const DECISION: &str = "---\nid: KIT-D2\ntitle: Name the speakers in every questionnaire\nstatus: decided\n---\n**Decision:** A questionnaire names Chris and Claude.\n";
const TICKET: &str = "---\nid: KIT-T3\ntype: bug\nstatus: todo\ntitle: Loader reads every texture twice\n---\nbody\n";
const ASKED: &str = "---\nid: KIT-Q1\nstatus: open\n---\n**Q:** Which compression should the loader apply to textures?\n\n## History\n- [2099-01-01] (asked) other\n";

fn seed(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\nquiet_hours: off\n");
    side.write("repo/.ai/decisions/KIT-D2-speakers.md", DECISION);
    side.write("repo/.ai/tickets/KIT-T3-loader.md", TICKET);
    side.write("repo/.ai/questions/KIT-Q1-compression.md", ASKED);
    hydrate(side, &side.repo);
}

/// The text both ways give for a call, the saved draft's path left out.
fn agreed(question: &str, options: &[(&str, &str)]) -> (i32, String) {
    let options: Vec<Value> = options.iter().map(|(label, description)| json!({ "label": label, "description": description })).collect();
    let extra = json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "AskUserQuestion",
        "tool_use_id": "toolu_9",
        "tool_input": { "questions": [{ "header": "Loader", "question": question, "options": options }] },
    });
    let (javascript, rust) = rider(CHECK, &[user("go"), assistant("Here is the choice.")], extra, seed);
    let plain = |text: &str| text.lines().filter(|l| !l.contains("refused-drafts")).collect::<Vec<_>>().join("\n").trim().to_string();
    assert_eq!((rust.0, plain(&rust.1)), (javascript.0, plain(&javascript.1)), "{question}");
    javascript
}

#[test]
fn every_failure_is_listed_once_as_the_javascript_lists_it() {
    let (status, text) = agreed(
        "Should you fix KIT-T3 now?",
        &[("Accept all three", "wait"), ("Later", "We keep the 3 minutes wait.")],
    );
    assert_eq!(status, 2);
    for gate in ["question-gate", "ids-described-gate", "speaker-names-gate", "question-standalone-gate", "question-bundle-gate"] {
        assert!(text.contains(&format!("== {gate} ==")), "{gate}: {text}");
    }
}

#[test]
fn the_store_gates_answer_as_the_javascript_does() {
    let choice = [
        ("(Recommended) Apply it", "Chris gets smaller files, for example a 40 MB map drops to 12 MB."),
        ("(Recommended) Skip it", "Chris keeps the files as they are, for example the 40 MB map."),
    ];
    let (status, text) = agreed("Which compression should the loader apply to textures at build time?", &choice[..1]);
    assert_eq!(status, 2, "{text}");
    assert!(text.contains("reask-gate"), "{text}");
    let (_, text) = agreed("Does the loader reading every texture twice need fixing before the next release?", &[("(Recommended) Loader reads every texture twice", "Chris gets a faster start, for example 2 seconds off.")]);
    assert!(text.contains("== question-grounded-gate =="), "{text}");
    let (_, text) = agreed("Name the speakers in every questionnaire, or leave it optional for Chris?", &choice[..1]);
    assert!(text.contains("decision-gate"), "{text}");
}

#[test]
fn a_questionnaire_call_starts_no_program_and_fits_the_budget() {
    let side = Side::new("cost");
    seed(&side);
    let questions = json!([{ "header": "Loader", "question": "How should the loader read its files at start?", "options": [
        { "label": "(Recommended) Read once", "description": "Chris gets a faster start, for example 2 seconds off." },
    ] }]);
    let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "cost", "cwd": side.repo, "tool_name": "AskUserQuestion",
        "tool_use_id": "toolu_1", "tool_input": { "questions": questions } });
    let call = side.env.iter().fold(TestCall::new(payload).cwd(&side.repo), |call, (name, value)| call.env(name, value));
    call.assert_within(CHECK, CHECK.budget()).expect("a questionnaire");
}
