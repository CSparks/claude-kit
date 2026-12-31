//! The working tree section after a fetch that failed. Each run of git here is one after the other.

mod common;

use common::{now_ms, Fixture, NOW};
use hook_orient::Orient;
use serde_json::json;

static ORIENT: Orient = Orient { facts: &NOW, wait: common::PATIENT };

#[test]
fn a_start_says_that_the_last_fetch_failed() {
    let fixture = Fixture::new("orient-fetch-failed");
    fixture.git(&["init", "-q", "-b", "main"]);
    fixture.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "one"]);
    fixture.git(&["remote", "add", "origin", "../nowhere.git"]);
    let start = |session: &str, at_ms: i64| {
        let payload = json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": session, "cwd": fixture.dir.path("repo") });
        fixture.call_of(payload).env("CLAUDE_KIT_RULES_APART", "1").now_ms(at_ms).run(&ORIENT).expect("orients").printed
    };
    let first = now_ms();
    start("s1", first);
    let printed = start("s2", first + 5_000);
    assert!(printed.contains("the last fetch failed"), "{printed}");
}
