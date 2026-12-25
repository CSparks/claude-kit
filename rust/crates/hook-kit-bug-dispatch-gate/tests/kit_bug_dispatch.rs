#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_kit_bug_dispatch_gate::CHECK;
use hook_parity::Side;
use serde_json::json;
use stop_fixture::{agree_in, assistant, costs_little, hydrate, tool, user};

fn ticket(side: &Side, id: &str, labels: &str, priority: &str, status: &str) {
    side.write(
        &format!("store/.ai/tickets/{id}-x.md"),
        &format!("---\nid: {id}\ntitle: {id} reader breaks\nstatus: {status}\npriority: {priority}\nlabels: [{labels}]\ncreated: 2026-06-01\n---\n"),
    );
}

fn store(side: &Side) {
    ticket(side, "KIT-T1", "kit-bug", "high", "todo");
    ticket(side, "KIT-T2", "kit-feature", "critical", "todo");
    ticket(side, "KIT-T3", "kit-bug", "low", "todo");
    ticket(side, "KIT-T4", "kit-bug, kit-queue", "high", "todo");
    ticket(side, "KIT-T5", "kit-bug", "high", "done");
    ticket(side, "KIT-T6", "kit-bug", "high", "doing");
    ticket(side, "KIT-T7", "kit-bug", "high", "todo");
    hydrate(side, &side.store);
    // The database was never told of this one, so a hook that lists no folder does not see it.
    ticket(side, "KIT-T8", "kit-bug", "high", "todo");
}

#[test]
fn it_lists_what_the_javascript_lists() {
    let rows = [user("go"), assistant("Saw KIT-T1 KIT-T2 KIT-T3 KIT-T4 KIT-T5 KIT-T6 and KIT-T7.")];
    let listed = agree_in(CHECK, &rows, json!({}), store);
    assert!(listed.javascript.stderr.contains("3 high/critical") || listed.javascript.stderr.contains("KIT-T1 [high]"), "{:?}", listed.javascript);
    let mut sent = rows.to_vec();
    sent.push(tool("a", "Agent", json!({ "prompt": "fix KIT-T1 and T2" })));
    sent.push(tool("m", "SendMessage", json!({ "message": "take KIT-T7" })));
    let quiet = agree_in(CHECK, &sent, json!({}), store);
    assert!(!quiet.javascript.stderr.contains("KIT-T1 [high]"), "{:?}", quiet.javascript);
    agree_in(CHECK, &[user("go"), assistant("Nothing.")], json!({}), store);
}

/// The store folder is never listed: the JavaScript, which lists it, sees the unhydrated ticket and the port does not.
#[test]
fn a_ticket_the_database_was_not_told_of_is_not_looked_for() {
    let report = hook_parity::compare(
        CHECK,
        |side| {
            side.write("t.jsonl", &stop_fixture::jsonl(&[user("go"), assistant("KIT-T1 and KIT-T8.")]));
            store(side);
        },
        |side| json!({ "hook_event_name": "Stop", "session_id": "fresh", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) }),
    );
    assert!(report.javascript.stderr.contains("KIT-T8 [high]"), "{:?}", report.javascript);
    assert!(report.rust.stderr.contains("KIT-T1 [high]") && !report.rust.stderr.contains("KIT-T8"), "{:?}", report.rust);
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
