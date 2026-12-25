//! The port against the JavaScript: a question typed in the turn holds the stop once, a turn without one passes.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_asked_gate::CHECK;
use serde_json::json;
use stop_fixture::{assistant, costs_little, rider, user};

#[test]
fn a_question_left_without_an_answer_is_held_as_the_javascript_holds_it() {
    let now = chrono_now();
    let mut asked = user("why does the loader stall on start?");
    asked["timestamp"] = json!(now);
    asked["origin"] = json!({ "kind": "human" });
    let (javascript, rust) = rider(CHECK, &[asked, assistant("Looking.")], json!({}), |_| {});
    assert_eq!(javascript.0, 2, "{javascript:?}");
    assert_eq!(rust.0, 2, "{rust:?}");
    assert_eq!(without_ids(&rust.1), without_ids(&javascript.1));
}

#[test]
fn a_turn_that_asked_nothing_passes() {
    let (javascript, rust) = rider(CHECK, &[user("go"), assistant("Done.")], json!({}), |_| {});
    assert_eq!((javascript.0, rust.0), (0, 0));
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}

/// A question's id is random in both.
fn without_ids(text: &str) -> String {
    let words = text.split(' ').map(|w| if w.starts_with("qa-") { "ID" } else { w });
    words.collect::<Vec<_>>().join(" ")
}

/// The time of the message: a session's first scan reads only the last minutes, by the clock of each way.
fn chrono_now() -> String {
    let ran = std::process::Command::new("node").args(["-e", "process.stdout.write(new Date().toISOString())"]).output().expect("node");
    String::from_utf8_lossy(&ran.stdout).into_owned()
}
