//! A write to a project whose store is under the data root, named with `--project`, routes the request (KIT-T2523).

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_core::testing::TestCall;
use hook_parity::Side;
use hook_request_gate::CHECK;
use kit_store::store_link::store_root_of;
use serde_json::json;
use stop_fixture::{assistant, hydrate, jsonl, tool, user};

/// Whether the stop is held after a turn that ran `command` while the central store `fw` got a new ticket.
fn held(command: &str) -> bool {
    let side = Side::new("central");
    let rows = [user("there needs to be a pause button"), tool("a", "Bash", json!({ "command": command })), assistant("Sure.")];
    side.write("t.jsonl", &jsonl(&rows));
    side.write("repo/.ai/tickets/GAM-T9-x.md", "---\nid: GAM-T9\nstatus: todo\n---\n");
    side.write("repo/.ai/config.yml", "ids:\n  key: \"GAM\"\n");
    hydrate(&side, &side.repo);
    side.write("data/projects/fw/config.yml", "ids:\n  key: \"FW\"\n");
    side.write("data/projects/fw/tickets/FW-T1-x.md", "---\nid: FW-T1\nstatus: todo\n---\n");
    side.write("registry.json", &format!("{{\"dataRoot\":\"{}/data\"}}", side.dir.replace('\\', "/")));
    let store = format!("{}/data/projects/fw", side.dir);
    let root = store_root_of("fw", &store, &format!("{}/registry.json", side.dir));
    assert!(!root.is_empty(), "the store's root is made");
    hydrate(&side, &root);
    let payload = json!({ "hook_event_name": "Stop", "session_id": "central", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) });
    let call = TestCall::new(payload).cwd(&side.repo);
    let call = side.env.iter().fold(call, |call, (name, value)| call.env(name, value));
    call.env("CLAUDE_KIT_REGISTRY", &format!("{}/registry.json", side.dir)).run(CHECK).expect("a verdict").is_refusal()
}

#[test]
fn a_write_to_a_central_store_named_with_project_routes_the_request() {
    assert!(!held("node \"/kit/scripts/t.mjs\" edit FW-T1 --section Notes --file draft.md --project fw"));
}

#[test]
fn a_central_store_nothing_named_still_routes_nothing() {
    assert!(held("node \"/kit/scripts/t.mjs\" edit FW-T1 --section Notes --file draft.md"));
}
