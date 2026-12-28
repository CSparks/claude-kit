//! What a running build holds waits inside the gate, reading the hold records and starting no program, and is judged again
//! from the top once no build compiles it. An edit of one file and a shell command that rewrites a tree wait here alike
//! (`Waiter`). Either counts as under way from its first moment, so a build that asks later starts after it (KIT-D236).
//! One whose turn is stopped meanwhile ends its wait.

use std::thread;
use std::time::{Duration, Instant};

use hook_core::{Answer, Call, CheckError};
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_store::hook_limits::hook_limit_ms;
use serde_json::Value;

use crate::stopped::is_stopped;
use crate::SCRIPT;

const LOOK_EVERY: Duration = Duration::from_millis(250);
/// How long what is waited for must stay free while a build queued before has not taken it: that build takes its hold
/// within a few polls, or something else keeps it from starting.
const HANDOVER: Duration = Duration::from_secs(5);
/// What of the check's limit is left for judging after the wait.
const JUDGE_MARGIN: Duration = Duration::from_secs(15);
/// The longest wait in whole seconds, for a session that wants a shorter one than the check's limit gives.
const WAIT_ENV: &str = "CLAUDE_KIT_EDIT_WAIT_S";
/// The event's note of how long it waited, for the check's budget.
const WAITED: &str = "holder-beat-waited";

/// What one look found once no build compiled.
pub enum Taken<R> {
    /// It goes ahead, and is marked where it needs to be.
    Free,
    /// A build took it meanwhile; no mark is left.
    Held(Value),
    Refused(R),
}

/// What waits for builds.
pub trait Waiter {
    type Refusal;
    /// The time of the judgements from here on: the event's, plus what has been waited.
    fn set_now(&mut self, now_ms: i64);
    /// Lets a build that asks from now on see the wait; refreshed at every look, it lapses soon after the looks stop.
    fn keep_open(&mut self);
    /// Whether a build that asked before the wait began is still queued for it.
    fn queued_ahead(&mut self) -> Result<bool, CheckError>;
    /// The build that compiles it.
    fn compiled(&mut self) -> Result<Option<Value>, CheckError>;
    fn take(&mut self) -> Result<Taken<Self::Refusal>, CheckError>;
}

/// How a wait ended.
pub enum End<R> {
    Free,
    Refused(R),
    Stopped,
    Failed(CheckError),
    /// The limit, or the end of the call's own time.
    AtCap,
}

pub struct Waited<R> {
    pub end: End<R>,
    /// The build that held it last.
    pub hold: Value,
    pub elapsed: Duration,
}

/// How long a wait may take: the check's own limit, or what is left of it, less the time to judge. `WAIT_ENV` only
/// shortens it.
fn wait_limit(call: &Call) -> Duration {
    if is_gate_dry_run(&call.env) {
        return Duration::ZERO;
    }
    let asked = call.env.get(WAIT_ENV).and_then(|text| text.trim().parse().ok()).map_or(Duration::MAX, Duration::from_secs);
    Duration::from_millis(hook_limit_ms(SCRIPT, &call.env) as u64).min(call.time_left()).saturating_sub(JUDGE_MARGIN).min(asked)
}

/// What the event waited so far, which is no cost of its check.
pub fn waited_ms(call: &Call) -> u32 {
    call.env.once(WAITED, "", |_| 0u32)
}

/// The build that compiles it, or once none does and none is about to, what taking it finds. `None` while a build queued
/// before is due.
fn look<W: Waiter>(waiter: &mut W, free_since: &mut Option<Instant>) -> Result<Option<Taken<W::Refusal>>, CheckError> {
    // The queue is read first: a ticket leaves it only once its hold is written.
    let due = waiter.queued_ahead()?;
    if let Some(hold) = waiter.compiled()? {
        *free_since = None;
        return Ok(Some(Taken::Held(hold)));
    }
    if due && free_since.get_or_insert_with(Instant::now).elapsed() < HANDOVER {
        return Ok(None);
    }
    waiter.take().map(Some)
}

/// Waits for the build of `hold` and every one that takes it after.
pub fn wait<W: Waiter>(call: &Call, waiter: &mut W, mut hold: Value) -> Waited<W::Refusal> {
    let limit = wait_limit(call);
    let started = Instant::now();
    let now = |started: Instant| call.clock.now_ms + started.elapsed().as_millis() as i64;
    let is_stopped = || is_stopped(call.payload.text("tool_use_id"));
    let mut free_since: Option<Instant> = None;
    let mut end = loop {
        let waited = started.elapsed();
        waiter.set_now(now(started));
        if waited >= limit || call.time_is_up() || is_stopped() {
            break End::AtCap;
        }
        waiter.keep_open();
        thread::sleep(LOOK_EVERY.min(limit - waited));
        waiter.set_now(now(started));
        let looked = look(waiter, &mut free_since);
        if is_stopped() {
            break End::Stopped;
        }
        match looked {
            Ok(Some(Taken::Free)) if !call.time_is_up() => break End::Free,
            Ok(Some(Taken::Free)) => break End::AtCap,
            Ok(Some(Taken::Held(newer))) => hold = newer,
            Ok(Some(Taken::Refused(refused))) => break End::Refused(refused),
            Ok(None) => {}
            Err(error) => break End::Failed(error),
        }
    };
    if matches!(end, End::AtCap) && is_stopped() {
        end = End::Stopped;
    }
    let elapsed = started.elapsed();
    let whole = u32::try_from(elapsed.as_millis()).unwrap_or(u32::MAX);
    call.env.once(WAITED, "", |_| whole);
    Waited { end, hold, elapsed }
}

pub(crate) fn with_log_fault(answer: Answer, failed: Option<String>) -> Answer {
    match failed {
        Some(error) => answer.fault(crate::wait_log::LOG_CHECK, error),
        None => answer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TestCall;
    use serde_json::json;

    #[test]
    fn the_wait_ends_15_s_before_the_checks_limit_and_a_session_may_only_shorten_it() {
        let wait = |asked: Option<&str>| {
            let mut call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit" })).build();
            asked.into_iter().for_each(|asked| call.env.set(WAIT_ENV, asked));
            call.deadline = Instant::now() + Duration::from_millis(hook_limit_ms(SCRIPT, &call.env) as u64);
            // What passed since the deadline was set.
            wait_limit(&call).as_secs_f64().round()
        };
        assert_eq!([None, Some("105"), Some("0"), Some("900"), Some("soon")].map(wait), [240.0, 105.0, 0.0, 240.0, 240.0]);
    }
}
