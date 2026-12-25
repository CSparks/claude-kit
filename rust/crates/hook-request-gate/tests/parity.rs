//! The port against the JavaScript: a request left unrecorded, routed by a command, by a dispatch, by a receipt and by
//! a capture, a plain question, and a request held once. Then the cost of an ordinary stop.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_core::testing::TestCall;
use hook_parity::{compare, Side};
use hook_request_gate::CHECK;
use serde_json::{json, Value};
use stop_fixture::{assistant, costs_little, hydrate, jsonl, tool, user};

fn payload(side: &Side) -> Value {
    json!({ "hook_event_name": "Stop", "session_id": "parity", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) })
}

// The database holds a project only once it has an item of it, under its own key: the fixture store has the kit's.
fn adopted(side: &Side) {
    side.write("repo/.ai/tickets/GAM-T9-x.md", "---\nid: GAM-T9\nstatus: todo\n---\n");
    side.write("repo/.ai/config.yml", "ids:\n  key: \"GAM\"\n");
    hydrate(side, &side.repo);
}

/// Outputs are compared before files; turn state is kept in files named after the fixture folder, which names its side.
fn status(rows: &[Value], seed: impl Fn(&Side)) -> i32 {
    let report = compare(
        CHECK,
        |side| {
            side.write("t.jsonl", &jsonl(rows));
            seed(side);
        },
        payload,
    );
    if let Err(why) = &report.verdict {
        assert!(why.contains("-repo.") || why.contains("differs: kit.sqlite") || why.contains("differs: state/block-once/"), "{why}");
    }
    assert_eq!(report.rust.status, report.javascript.status, "{:?}", report.rust);
    report.javascript.status
}

#[test]
fn a_request_is_held_as_the_javascript_holds_it() {
    let asked = user("there needs to be a pause button");
    assert_eq!(status(&[asked.clone(), assistant("Sure.")], adopted), 2);
    assert_eq!(status(&[asked.clone(), tool("a", "Bash", json!({ "command": "cap feature \"pause button\"" })), assistant("Sure.")], adopted), 0);
    assert_eq!(status(&[asked.clone(), tool("a", "Agent", json!({ "prompt": "x [maintainer-words: \"pause\"]" })), assistant("Sure.")], adopted), 0);
    assert_eq!(status(&[asked.clone(), assistant("KIT-T3 filed.")], adopted), 0);
    assert_eq!(status(&[user("what does the loader do?"), assistant("It loads.")], adopted), 0);
    assert_eq!(status(&[user("at some point the plan had a kink"), assistant("Yes.")], adopted), 0);
    let captured = |side: &Side| {
        side.write("repo/.ai/inbox/note.md", "a pause button\n");
        adopted(side);
    };
    assert_eq!(status(&[asked.clone(), assistant("Sure.")], captured), 0);
    // A message another session or a task wrote is not his: the request before it still counts, with its receipt.
    let mut peer = user("the build finished");
    peer["origin"] = json!({ "kind": "peer" });
    assert_eq!(status(&[asked.clone(), assistant("KIT-T3 filed."), peer.clone(), assistant("Noted.")], adopted), 0);
    assert_eq!(status(&[asked, assistant("Sure."), peer, assistant("Noted.")], adopted), 2);
}

/// A project with a store and not one item: the database holds no row of it.
fn empty(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"NEW\"\n");
    hydrate(side, &side.repo);
}

#[test]
fn a_project_without_items_is_held_as_the_javascript_holds_it() {
    assert_eq!(status(&[user("there needs to be a pause button"), assistant("Sure.")], empty), 2);
}

#[test]
fn a_database_that_cannot_answer_passes_and_says_so() {
    let side = Side::new("nodb");
    side.write("t.jsonl", &jsonl(&[user("there needs to be a pause button"), assistant("Sure.")]));
    empty(&side);
    let call = TestCall::new(payload(&side)).cwd(&side.repo);
    let call = side.env.iter().fold(call, |call, (name, value)| call.env(name, value));
    let answer = call.env("CLAUDE_KIT_DB", &format!("{}/absent.sqlite", side.dir)).run(CHECK).expect("a verdict");
    assert!(!answer.is_refusal());
    assert!(answer.notes.contains("could not check"), "{answer:?}");
}

#[test]
fn one_request_is_held_once() {
    let side = Side::new("once");
    side.write("t.jsonl", &jsonl(&[user("there needs to be a pause button"), assistant("Sure.")]));
    adopted(&side);
    let stop = || {
        let call = TestCall::new(payload(&side)).cwd(&side.repo);
        side.env.iter().fold(call, |call, (name, value)| call.env(name, value)).run(CHECK).expect("a verdict")
    };
    assert!(stop().is_refusal());
    assert!(!stop().is_refusal());
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
