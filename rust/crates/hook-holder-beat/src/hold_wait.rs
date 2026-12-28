//! An edit a running build holds waits inside the gate, reading the hold records and starting no program, and is judged
//! again from the top once no build compiles its file. It counts as an edit under way from its first moment, so a build
//! that asks later starts after it (KIT-D236). An edit whose turn is stopped meanwhile ends its wait and claims nothing.

use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use hook_core::{Answer, Call, CheckError, Verdict};
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_broker::builds::batch_refusal::{edit_key, note_batch_refusal};
use kit_broker::slots::build_write_hold::{is_queued_ahead, note_refused_edit, still_held_message, HoldContext};
use kit_broker::slots::write_window::{kind, open_window, Place};
use kit_store::hook_limits::hook_limit_ms;
use kit_store::tool_writes::same_writer_id;
use serde_json::Value;

use crate::wait_log::{outcome, EditLog};
use crate::stopped::is_stopped;
use crate::{is_round, Edit, Refused, HOLDER_CHECK, SCRIPT};

const LOOK_EVERY: Duration = Duration::from_millis(250);
/// How long a file must stay free while a build queued before the edit has not taken it: that build takes its hold within
/// a few polls, or something else keeps it from starting.
const HANDOVER: Duration = Duration::from_secs(5);
/// What of the check's limit is left for judging the edit after its wait.
const JUDGE_MARGIN: Duration = Duration::from_secs(15);
/// The longest wait in whole seconds, for a session that wants a shorter one than the check's limit gives.
const WAIT_ENV: &str = "CLAUDE_KIT_EDIT_WAIT_S";
/// The event's note of how long its edit waited, for the check's budget.
pub(crate) const WAITED: &str = "holder-beat-waited";

/// The (file, writer) of every edit that waits in this process.
static WAITING: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// An edit's place among those waiting, left when dropped.
struct Waiting((String, String));

impl Waiting {
    /// The other writer when one already waits for `file`: both would be freed in the same instant, before either wrote.
    fn join(file: &str, writer: &str) -> Result<Waiting, String> {
        let file = file.replace('\\', "/");
        let file = if cfg!(windows) { file.to_lowercase() } else { file };
        let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, other)) = waiting.iter().find(|(one, by)| *one == file && !same_writer_id(by, writer)) {
            return Err(other.clone());
        }
        let place = (file, writer.to_string());
        waiting.push(place.clone());
        Ok(Waiting(place))
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = waiting.iter().position(|place| *place == self.0) {
            waiting.remove(at);
        }
    }
}

/// How long an edit may wait: the check's own limit, or what is left of it, less the time to judge. `WAIT_ENV` only
/// shortens it.
fn wait_limit(call: &Call) -> Duration {
    if is_gate_dry_run(&call.env) {
        return Duration::ZERO;
    }
    let asked = call.env.get(WAIT_ENV).and_then(|text| text.trim().parse().ok()).map_or(Duration::MAX, Duration::from_secs);
    Duration::from_millis(hook_limit_ms(SCRIPT, &call.env) as u64).min(call.time_left()).saturating_sub(JUDGE_MARGIN).min(asked)
}

impl Edit<'_> {
    /// Waits for the build of `hold` and every one that takes the file after it, then lands or refuses the edit.
    pub(crate) fn wait_out(&mut self, writer: &str, mut hold: Value) -> Verdict {
        let call = self.call;
        let _place = match Waiting::join(&self.file, writer) {
            Ok(place) => place,
            Err(other) => return Ok(self.refuse(self.other_waits(&other))),
        };
        let mut log = EditLog::new(call, &self.tree, &self.rel, &self.agent);
        log.begin(&hold);
        let limit = wait_limit(call);
        let started = Instant::now();
        let mut failure: Option<CheckError> = None;
        let mut free_since: Option<Instant> = None;
        loop {
            let waited = started.elapsed();
            self.now = call.clock.now_ms + waited.as_millis() as i64;
            if waited >= limit || call.time_is_up() || self.is_stopped() {
                break;
            }
            // The window that makes this edit under way; refreshed while it waits, it lapses soon after it stops.
            note_refused_edit(&self.file, writer, self.at());
            thread::sleep(LOOK_EVERY.min(limit - waited));
            self.now = call.clock.now_ms + started.elapsed().as_millis() as i64;
            let judged = self.judge_if_free(writer, &hold, &mut free_since);
            if self.is_stopped() {
                break;
            }
            match judged {
                Ok(None) if !call.time_is_up() => {
                    self.admit(writer);
                    self.note_waited(started);
                    let failed = log.end(outcome::LANDED, self.now, Some(&hold), &[]);
                    return Ok(with_log_fault(Answer::pass(), failed));
                }
                Ok(None) => break,
                Ok(Some(Refused::Held(newer))) => hold = newer,
                Ok(Some(Refused::HandingOver)) => {}
                Ok(Some(refused)) => {
                    self.note_waited(started);
                    return Ok(self.refuse_logged(refused, log, Some(&hold)));
                }
                Err(error) => {
                    failure = Some(error);
                    break;
                }
            }
        }
        self.note_waited(started);
        if self.is_stopped() {
            return Ok(self.stop(writer, log, &hold));
        }
        let ended = if failure.is_some() || call.time_is_up() { outcome::FAILED } else { outcome::AT_CAP };
        let text = still_held_message(&self.rel, &hold, started.elapsed().as_secs(), &self.left_broken(writer), self.at());
        note_refused_edit(&self.file, writer, self.at());
        let scope: Vec<String> = hold.get("scope").and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
        let _ = note_batch_refusal(&self.file, writer, &scope, &edit_key(call.payload.tool_input()), self.now, &call.env);
        let mut answer = with_log_fault(Answer::refuse(text), log.end(ended, self.now, Some(&hold), &[]));
        if let Some(error) = failure {
            answer = answer.fault("checkout-holder", error);
        }
        Ok(answer)
    }

    fn is_stopped(&self) -> bool {
        is_stopped(self.call.payload.text("tool_use_id"))
    }

    /// Ends the wait of a stopped turn: the window it kept open is over, so no build waits for an edit that never comes. The
    /// refusal reaches nobody but the event's other checks, which then take back what they noted of the edit.
    fn stop(&self, writer: &str, log: EditLog, hold: &Value) -> Answer {
        let call = self.call;
        let _ = open_window(&self.file, writer, 0, kind::REFUSED, self.now, Place { cwd: &call.cwd, env: &call.env });
        let text = format!("BLOCKED: the turn was stopped while the edit of {} waited for a build, so it was not made (check-id {HOLDER_CHECK}).", self.rel);
        with_log_fault(Answer::refuse(text), log.end(outcome::STOPPED, self.now, Some(hold), &[]))
    }

    /// The build that compiles the file, or once none does and none is about to, the whole judgement again. `last` is the
    /// build the edit waited for until now.
    fn judge_if_free(&self, writer: &str, last: &Value, free_since: &mut Option<Instant>) -> Result<Option<Refused>, CheckError> {
        // The first judgement found the file reachable: asking again at every look would read the whole crate.
        let reachable = |_: &str| false;
        let at = HoldContext { unreachable: &reachable, ..self.at() };
        // The queue is read first: a ticket leaves it only once its hold is written.
        let due = is_queued_ahead(&self.file, writer, self.call.clock.now_ms, at)?;
        if let Some(hold) = self.holding(writer, at)? {
            *free_since = None;
            // An exception that does not count in a round may let the edit into the build after it.
            return if is_round(last) && !is_round(&hold) { self.refusal(writer) } else { Ok(Some(Refused::Held(hold))) };
        }
        if due && free_since.get_or_insert_with(Instant::now).elapsed() < HANDOVER {
            return Ok(Some(Refused::HandingOver));
        }
        self.refusal(writer)
    }

    fn note_waited(&self, started: Instant) {
        let waited = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
        self.call.env.once(WAITED, "", |_| waited);
    }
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
