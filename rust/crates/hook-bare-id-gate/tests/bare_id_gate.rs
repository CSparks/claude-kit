#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_bare_id_gate::CHECK;
use serde_json::json;
use stop_fixture::{agree, agree_in, assistant, costs_little, user};

#[test]
fn it_warns_as_the_javascript_does() {
    for reply in [
        "I closed KIT-T12 and run-2026-11-21-a.",
        "Agents:\nabc1234f def5678a 0123abcd KIT-T1",
        "The reader is faster now.\n`KIT-T1` and \"KIT-T2\" are quoted.",
        "abc1234 fix the reader | KIT-T1 | pushed",
    ] {
        agree(CHECK, &[user("go"), assistant(reply)]);
    }
    let warned = agree(CHECK, &[user("go"), assistant("Done, see RDG-D146.")]);
    assert!(warned.javascript.stderr.contains("Ids the maintainer cannot read"), "{:?}", warned.javascript);
    agree_in(CHECK, &[user("go")], json!({ "last_assistant_message": "See KIT-T9." }), |_| {});
    agree_in(CHECK, &[user("go"), assistant("KIT-T9")], json!({ "stop_hook_active": true }), |_| {});
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
