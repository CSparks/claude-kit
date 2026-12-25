//! Session starts that took too long. They come too rarely for the windows of [`crate::excess`], so the late ones are kept
//! in a file, which outlives the service.

use std::fs;

use hook_core::budget::EXCESS;
use hook_core::runs::WHOLE_EVENT;
use hook_core::{Event, Run};

pub const FILE: &str = "slow-starts.txt";

/// Keeps the start when it was slow, and says how many of the last day were. 0 for any other event.
pub fn late(file: &str, at_ms: i64, event: Event, runs: &[Run]) -> usize {
    let is_slow = event == Event::SessionStart && runs.iter().any(|run| run.hook == WHOLE_EVENT && run.ms > EXCESS.start_ms);
    if !is_slow {
        return 0;
    }
    let kept = fs::read_to_string(file).unwrap_or_default();
    let mut late: Vec<i64> = kept.lines().filter_map(|line| line.parse().ok()).filter(|at| at_ms - at < EXCESS.starts_ms).collect();
    late.push(at_ms);
    // A file that cannot be written costs the count of this start.
    let _ = fs::write(file, late.iter().map(|at| format!("{at}\n")).collect::<String>());
    late.len()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use hook_core::run::Answered;
    use hook_core::runs::Did;
    use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
    use hook_core::{Budget, Call, Outcome};
    use serde_json::{json, Value};

    use super::*;
    use crate::meter::Meter;

    const HOUR: i64 = 60 * 60_000;

    #[test]
    fn a_second_slow_session_start_in_a_day_is_filed_though_the_service_was_restarted() {
        static FILED: Mutex<Vec<Value>> = Mutex::new(Vec::new());
        fn file(_: &Call, tickets: &[Value]) -> Vec<String> {
            FILED.lock().unwrap().extend_from_slice(tickets);
            vec!["KIT-T900".to_string(); tickets.len()]
        }
        let dir = TempDir::new("slow-starts");
        // A meter of its own each time, as after a restart.
        let start = |event: &str, hours: i64, ms: f64| {
            let call = TestCall::new(json!({ "hook_event_name": event, "session_id": "s1" })).now_ms(TEST_NOW_MS + hours * HOUR).build();
            let run = |hook, ms| Run { hook, ms, starts: 0, budget: Budget::ORDINARY, did: Did::Nothing };
            let runs = vec![run("orient", ms - 200.0), run("framework-pin", 100.0), run(WHOLE_EVENT, ms)];
            Meter::filing_with(dir.path("times.jsonl"), file).note(&call, Answered { outcome: Outcome::default(), runs, failures: Vec::new() });
        };
        start("SessionStart", 0, 4_000.0);
        start("SessionStart", 25, 4_000.0);
        start("SessionStart", 26, 2_900.0);
        start("Stop", 27, 9_000.0);
        start("SessionStart", 30, 5_000.0);
        let until = Instant::now() + Duration::from_secs(10);
        while FILED.lock().unwrap().is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let filed = FILED.lock().unwrap();
        assert_eq!(filed.len(), 1, "{filed:?}");
        assert_eq!(filed[0]["shape"], "hook-excess:session-start-time:orient");
        assert!(filed[0]["title"].as_str().unwrap().contains("2 session starts in a day took over 3 s"), "{filed:?}");
    }
}
