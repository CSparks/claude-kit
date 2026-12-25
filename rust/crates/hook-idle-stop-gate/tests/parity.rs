//! The port against the JavaScript: a loop ruling with nothing running, a wakeup, a stop he asked for and no ruling.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_idle_stop_gate::CHECK;
use serde_json::{json, Value};
use stop_fixture::{assistant, costs_little, rider, tool, user};

fn agreed(rows: &[Value], ruled: bool) -> i32 {
    let (javascript, rust) = rider(CHECK, rows, json!({}), |side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\nloop_rulings: [KIT-D1]\n");
        if ruled {
            side.write("repo/.ai/decisions/KIT-D1-loop.md", "---\nid: KIT-D1\nstatus: decided\n---\nloop\n");
        }
    });
    assert_eq!(rust, javascript);
    javascript.0
}

#[test]
fn an_idle_stop_is_held_as_the_javascript_holds_it() {
    assert_eq!(agreed(&[user("go"), assistant("Done.")], true), 2);
    assert_eq!(agreed(&[user("go"), tool("w", "ScheduleWakeup", json!({})), assistant("Done.")], true), 0);
    assert_eq!(agreed(&[user("stop"), assistant("Stopped.")], true), 0);
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
