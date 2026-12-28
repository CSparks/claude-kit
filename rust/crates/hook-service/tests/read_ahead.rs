//! Which sessions the service reads ahead for: one at its first event unless that is the prompt, and at a start those
//! seen within the hour.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use hook_core::testing::{TempDir, TestCall};
use hook_service::ahead::{Ahead, LOG, SESSIONS};
use kit_base::Env;
use serde_json::{json, Value};

const HOUR: i64 = 60 * 60 * 1000;
const NOW: i64 = 1_800_000_000_000;

struct Service(TempDir);

impl Service {
    fn ahead(&self) -> Ahead {
        Ahead::on(&self.0.path(""), &self.0.path("kit"), &Env::from_process())
    }

    fn saw(&self, ahead: &Ahead, session: &str, event: &str, at: i64) {
        let payload = json!({ "hook_event_name": event, "session_id": session, "transcript_path": self.0.path(&format!("{session}.jsonl")) });
        ahead.saw(&TestCall::new(payload).cwd(&self.0.path("repo")).now_ms(at).build());
    }

    /// The sessions read ahead so far, once there are `count` of them.
    fn read(&self, count: usize) -> Vec<String> {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let log = fs::read_to_string(self.0.path(LOG)).unwrap_or_default();
            let mut read: Vec<String> = log.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()).filter_map(|line| line["session"].as_str().map(str::to_string)).collect();
            if read.len() >= count || Instant::now() > until {
                read.sort();
                return read;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn a_session_is_read_ahead_at_its_first_event_and_again_by_the_next_service() {
    let service = Service(TempDir::new("read-ahead"));
    let first = service.ahead();
    service.saw(&first, "asked", "UserPromptSubmit", NOW);
    service.saw(&first, "worked", "PreToolUse", NOW);
    service.saw(&first, "worked", "PostToolUse", NOW);
    service.saw(&first, "old", "PreToolUse", NOW - 2 * HOUR);
    assert_eq!(service.read(2), ["old", "worked"], "once each, and a prompt that came first reads for itself");

    let kept = fs::read_to_string(service.0.path(SESSIONS)).expect("the sessions are kept");
    assert!(kept.contains("asked") && kept.contains("worked"), "{kept}");

    fs::remove_file(service.0.path(LOG)).expect("the log");
    service.ahead().start(NOW + 1);
    assert_eq!(service.read(2), ["asked", "worked"], "the one two hours old is not read");

    fs::remove_file(service.0.path(LOG)).expect("the log");
    service.ahead().start(NOW + 2 * HOUR);
    thread::sleep(Duration::from_millis(100));
    assert_eq!(service.read(0), Vec::<String>::new(), "none is live two hours on");
}
