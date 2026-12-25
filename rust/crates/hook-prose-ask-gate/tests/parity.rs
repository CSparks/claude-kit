//! The port against the JavaScript: a hard ask, a soft ask answering his question, a turn with a questionnaire and a
//! brainstorming question. Then the cost of an ordinary stop.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_parity::Side;
use hook_prose_ask_gate::CHECK;
use serde_json::{json, Value};
use stop_fixture::{assistant, both, costs_little, tool, user};

/// The status both gave. The refusal's text differs on purpose: the port suggests no rewording of the reply's own
/// sentence and points to a questionnaire (KIT-T2310).
fn status(rows: &[Value]) -> i32 {
    let report = both(CHECK, rows, json!({}), |side: &Side| side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n"));
    assert_eq!(report.javascript.status, report.rust.status, "{:?}", report.first_difference);
    report.javascript.status
}

#[test]
fn a_prose_ask_is_held_as_the_javascript_holds_it() {
    assert_eq!(status(&[user("go"), assistant("The road is built. The rest is waiting on you.")]), 2);
    assert_eq!(status(&[user("go"), assistant("Done. Let me know which colour to use.")]), 2);
    assert_eq!(status(&[user("why is it slow?"), assistant("A lock. Let me know if that helps.")]), 0);
    assert_eq!(status(&[user("go"), tool("q", "AskUserQuestion", json!({ "questions": [] })), assistant("The rest is waiting on you.")]), 0);
    assert_eq!(status(&[user("go"), tool("s", "Skill", json!({ "skill": "superpowers:brainstorming" })), assistant("What do you want to be afraid of?")]), 0);
    assert_eq!(status(&[user("go"), assistant("What do you want to be afraid of?")]), 2);
    assert_eq!(status(&[user("go"), assistant("The counter starts at zero.")]), 0);
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
