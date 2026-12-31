//! A start that does not wait for its sections: it prints an earlier start's in their place, and the session hears the rest.

mod common;

use std::time::{Duration, Instant};

use common::{now_ms, Fixture};
use hook_orient::Orient;
use kit_background_facts::Facts;
use serde_json::json;

const PATIENCE: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(20);
static BESIDE: Facts = Facts::starting_with(|job| drop(std::thread::spawn(move || job.run())));
static HASTY: Orient = Orient { facts: &BESIDE, wait: Duration::ZERO };

fn start(fixture: &Fixture, session: &str) -> String {
    let payload = json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": session, "cwd": fixture.dir.path("repo") });
    fixture.call_of(payload).env("CLAUDE_KIT_RULES_APART", "1").run(&HASTY).expect("orients").printed
}

/// What the session hears once a line holding `wanted` is among it.
fn heard(session: &str, wanted: &str) -> String {
    let until = Instant::now() + PATIENCE;
    let mut heard = Vec::new();
    while Instant::now() < until && !heard.iter().any(|line: &String| line.contains(wanted)) {
        heard.extend(BESIDE.news(session, now_ms()));
        std::thread::sleep(POLL);
    }
    heard.join("\n")
}

#[test]
fn a_slow_section_is_an_earlier_starts_and_what_it_adds_is_told_later() {
    let fixture = Fixture::new("slow-disk");
    fixture.git(&["init", "-q"]);
    fixture.dir.write("repo/.ai/ROADMAP.md", "- M1 the parser\n");

    let first = start(&fixture, "s1");
    assert!(first.contains("--- THE REST OF THE ORIENTATION") && first.contains("not checked yet"), "{first}");
    assert!(first.contains("--- IDENTITY & PROCESS (main thread) ---") && first.contains("context: orient "), "{first}");
    assert!(heard("s1", "M1 the parser").contains("--- Plan-of-record"));

    fixture.dir.write("repo/.ai/ROADMAP.md", "- M1 the parser\n- M2 the printer\n");
    let second = start(&fixture, "s2");
    assert!(second.contains("--- FROM AN EARLIER START (checked under a minute ago), as the disk answers slowly now"), "{second}");
    assert!(second.find("FROM AN EARLIER START") < second.find("--- IDENTITY & PROCESS"), "{second}");
    assert!(second.contains("M1 the parser") && !second.contains("M2 the printer"), "{second}");
    let heard = heard("s2", "M2 the printer");
    assert!(heard.contains("--- What the slow part of this session's start has to add ---") && !heard.contains("half done"), "{heard}");
}
