//! The port against the JavaScript: a sectioned closing reply, a long one, a plain one and a repeated stop.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_closing_reply_gate::CHECK;
use serde_json::json;
use stop_fixture::{assistant, costs_little, rider, user};

fn agreed(reply: &str, extra: serde_json::Value) -> i32 {
    let (javascript, rust) = rider(CHECK, &[user("is the loader fixed?"), assistant(reply)], extra, |side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    });
    assert_eq!(rust, javascript);
    javascript.0
}

#[test]
fn a_closing_reply_is_judged_as_the_javascript_judges_it() {
    assert_eq!(agreed("## Summary\nThe loader is fixed.", json!({})), 2);
    assert_eq!(agreed("Yes, the loader is fixed.", json!({})), 0);
    assert_eq!(agreed(&format!("Yes. {}", "The loader now starts at once. ".repeat(40)), json!({})), 0);
    assert_eq!(agreed("## Summary\nThe loader is fixed.", json!({ "stop_hook_active": true })), 0);
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
