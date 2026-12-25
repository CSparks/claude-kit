#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_open_fault_dispatch::CHECK;
use serde_json::json;
use stop_fixture::{agree, agree_in, assistant, costs_little, tool, user};

#[test]
fn it_blocks_and_passes_as_the_javascript_does() {
    let blocked = agree(CHECK, &[user("status?"), assistant("Still open: the curb gap is not fixed.")]);
    assert_eq!(blocked.javascript.status, 2);
    for reply in [
        "There are no known faults.",
        "The questionnaire is still open.",
        "The known fault is fixed.",
        "Two bugs remain; the page is still open.",
        "A bug, a test, or a crash would count.",
    ] {
        agree(CHECK, &[user("status?"), assistant(reply)]);
    }
    let resumed = agree(CHECK, &[user("go"), tool("m", "SendMessage", json!({ "to": "a" })), assistant("Known bugs remain.")]);
    assert_eq!(resumed.javascript.status, 0);
    // A queued broker job is live work.
    let live = agree_in(CHECK, &[user("go"), assistant("Known bugs remain.")], json!({}), |side| {
        side.write("repo/target/broker/queue/j1.json", "{}");
    });
    assert_eq!(live.javascript.status, 0);
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
