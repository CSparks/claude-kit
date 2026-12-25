//! The port against the JavaScript on a project with something due, at a session start and at a stop, and the cost of
//! an ordinary stop.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_core::testing::TestCall;
use hook_core::Budget;
use hook_housekeeping::CHECK;
use hook_parity::{compare, Side};
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("repo/.ai/tickets/KIT-T1-old.md", "---\nid: KIT-T1\ntype: bug\nstatus: review\ntitle: Loader\nupdated: 2020-01-01\n---\nbody\n");
    side.write("repo/.ai/tickets/KIT-T2-stuck.md", "---\nid: KIT-T2\ntype: bug\nstatus: doing\ntitle: Saver\nupdated: 2020-01-01\n---\nbody\n");
    side.write("repo/src/a.rs", "fn a() {}\n");
    side.git(&["add", "-A"]);
    side.git(&["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "seed"]);
    stop_fixture::hydrate(side, &side.repo);
}

fn payload(event: &str, side: &Side) -> Value {
    json!({ "hook_event_name": event, "session_id": "parity", "cwd": side.repo })
}

/// Outputs are compared before files, so a difference in the database's own files means the outputs agree.
fn agreed(event: &str) {
    let report = compare(CHECK, seed, |side| payload(event, side));
    if let Err(why) = &report.verdict {
        // The JavaScript caches the ticket heads it read from the files; the port reads the database.
        assert!(why.contains("differs: kit.sqlite") || why.contains("differs: cache/ticket-heads-"), "{why}");
    }
}

#[test]
fn a_session_start_lists_what_the_javascript_lists() {
    agreed("SessionStart");
}

#[test]
fn a_stop_says_what_the_javascript_says() {
    agreed("Stop");
}

#[test]
fn an_ordinary_stop_starts_one_program() {
    let side = Side::new("cost");
    seed(&side);
    let call = side.env.iter().fold(TestCall::new(payload("Stop", &side)).cwd(&side.repo), |call, (name, value)| call.env(name, value));
    // The count of unpushed commits is one `git log`.
    let budget = Budget { ms: 500, starts: 1 };
    assert!(budget.starts <= CHECK.budget().starts);
    call.assert_within(CHECK, budget).expect("a stop");
}
