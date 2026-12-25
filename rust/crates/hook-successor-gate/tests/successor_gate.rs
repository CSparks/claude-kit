#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_successor_gate::CHECK;
use serde_json::json;
use stop_fixture::{agree_in, assistant, costs_little, user};

#[test]
fn it_lists_what_the_javascript_lists() {
    let rows = [user("go"), assistant("Done.")];
    // Only a recent row is listed, by the machine's clock in both hooks.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_millis() as i64;
    let at = kit_base::iso_time::iso_string(now - 3_600_000);
    let row = json!({ "ts": at, "firstSeen": at, "id": "abc123", "scope": "implementer", "status": "killed", "task": "work", "tickets": ["KIT-T1"] });
    let listed = agree_in(CHECK, &rows, json!({}), |side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        side.write("repo/.ai/tickets/KIT-T1-x.md","---\nid: KIT-T1\nstatus: doing\n---\n");
        side.write("repo/.ai/agents.jsonl", &format!("{row}\n"));
        stop_fixture::hydrate(side, &side.repo);
    });
    assert!(listed.javascript.stderr.contains("left work open"), "{:?}", listed.javascript);
    agree_in(CHECK, &rows, json!({}), |_| {});
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
