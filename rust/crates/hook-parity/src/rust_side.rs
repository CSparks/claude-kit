//! Runs a check of `hook-core` inside a fixture and gives what its hook would have ended with.

use std::time::{Duration, Instant};

use hook_core::outcome::{file_tickets, outcome_of};
use hook_core::{Answer, Call,Check, Payload};
use kit_base::Clock;
use serde_json::Value;

use crate::side::{kit_root, Side};
use crate::Outcome;

const CHECK_TIME: Duration = Duration::from_secs(60);

/// A check that fails is filed in the fixture's store and told in `checkFault`'s words, as the hook does it.
pub fn run_rust(check: &dyn Check, payload: &Value, side: &Side) -> Outcome {
    let call = Call {
        payload: Payload::from_value(payload.clone()).expect("a case names its event"),
        env: side.env.clone(),
        clock: Clock::system(),
        cwd: side.repo.clone(),
        command_dir: String::new(),
        kit_root: kit_root(),
        deadline: Instant::now() + CHECK_TIME,
    };
    // The JavaScript writes a warning to standard error alone, where no agent reads it.
    let verdict = hook_core::judged(check, &call).map(|answer| {
        let warnings = answer.warnings.clone();
        Answer { warnings: String::new(), ..answer }.note(&warnings)
    });
    let ended = outcome_of(check, verdict, &call, &|tickets| file_tickets(&call, tickets));
    Outcome { status: ended.status, stdout: ended.stdout, stderr: ended.stderr }
}
