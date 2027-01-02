//! The wait of one held edit (`hold_wait`), and what it ends in: it lands, or it is refused and leaves no mark.

use std::sync::{Mutex, PoisonError};

use hook_core::{Answer, CheckError, Verdict};
use kit_broker::builds::batch_refusal::{edit_key, note_batch_refusal};
use kit_broker::slots::build_write_hold::{is_queued_ahead, note_refused_edit};
use kit_broker::slots::write_window::{withdraw_window, Place};
use kit_store::tool_writes::same_writer_id;
use serde_json::Value;

use crate::hold_wait::{wait, with_log_fault, End, Taken, Waiter};
use crate::wait_log::{outcome, EditLog};
use crate::{Edit, Refused, HOLDER_CHECK};

/// A writer id no build carries, so the queued builds of every writer count, the edit's own too.
pub const NO_WRITER: &str = "-";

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

struct EditWaiter<'e, 'a> {
    edit: &'e mut Edit<'a>,
    writer: &'e str,
    /// When the edit was first asked, by an earlier refused try if there was one.
    asked: i64,
}

impl Waiter for EditWaiter<'_, '_> {
    type Refusal = Refused;

    fn set_now(&mut self, now_ms: i64) {
        self.edit.now = now_ms;
    }

    fn keep_open(&mut self) {
        self.asked = note_refused_edit(&self.edit.file, self.writer, self.edit.at());
        self.edit.keep_the_message(self.writer);
    }

    fn queued_ahead(&mut self) -> Result<bool, CheckError> {
        Ok(is_queued_ahead(&self.edit.file, NO_WRITER, self.asked, self.edit.at())?)
    }

    // The first judgement found the file reachable, so that is not asked at every look.
    fn compiled(&mut self) -> Result<Option<Value>, CheckError> {
        self.edit.compiled_by(None)
    }

    fn take(&mut self) -> Result<Taken<Refused>, CheckError> {
        Ok(match self.edit.refusal_or_mark(self.writer)? {
            None => Taken::Free,
            Some(Refused::Held(hold)) => Taken::Held(hold),
            Some(refused) => Taken::Refused(refused),
        })
    }
}

impl Edit<'_> {
    /// Waits for the build of `hold` and every one that takes the file after it, then lands or refuses the edit.
    pub(crate) fn wait_out(&mut self, writer: &str, hold: Value) -> Verdict {
        let call = self.call;
        // A mark left by an earlier try would keep the build waiting for this edit.
        self.unmark_waiting(writer);
        let _place = match Waiting::join(&self.file, writer) {
            Ok(place) => place,
            Err(other) => return Ok(self.refuse(self.other_waits(&other))),
        };
        let mut log = EditLog::new(call, &self.tree, &self.rel, &self.agent);
        log.begin(&hold);
        let waited = call.env.timed("beat.wait", || wait(call, &mut EditWaiter { edit: self, writer, asked: call.clock.now_ms }, hold));
        let hold = waited.hold;
        let failure = match waited.end {
            End::Free => {
                if let Some(refused) = self.admit(writer)? {
                    return Ok(self.refuse_logged(refused, log, Some(&hold)));
                }
                let failed = log.end(outcome::LANDED, self.now, Some(&hold), &[]);
                return Ok(with_log_fault(Answer::pass(), failed));
            }
            End::Refused(refused) => return Ok(self.refuse_logged(refused, log, Some(&hold))),
            End::Stopped => {
                self.unmark_the_message(writer);
                return Ok(self.stop(writer, log, &hold));
            }
            End::Failed(error) => Some(error),
            End::AtCap => None,
        };
        // The last look may have let the edit through too late.
        self.unmark_the_message(writer);
        let ended = if failure.is_some() || call.time_is_up() { outcome::FAILED } else { outcome::AT_CAP };
        let text = self.held_text(&hold, waited.elapsed.as_secs(), &self.left_broken(writer));
        note_refused_edit(&self.file, writer, self.at());
        let scope: Vec<String> = hold.get("scope").and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
        let _ = note_batch_refusal(&self.file, writer, &scope, &edit_key(call.payload.tool_input()), self.now, &call.env);
        self.hold_back_the_message(writer, &scope);
        let mut answer = with_log_fault(Answer::refuse(text), log.end(ended, self.now, Some(&hold), &[]));
        if let Some(error) = failure {
            answer = answer.fault("checkout-holder", error);
        }
        Ok(answer)
    }

    /// Ends the wait of a stopped turn: the edit is withdrawn, so no build waits for one that never comes. The
    /// refusal reaches nobody but the event's other checks, which then take back what they noted of the edit.
    fn stop(&self, writer: &str, log: EditLog, hold: &Value) -> Answer {
        let call = self.call;
        let _ = withdraw_window(&self.file, writer, self.now, Place { cwd: &call.cwd, env: &call.env });
        let text = format!("BLOCKED: the turn was stopped while the edit of {} waited for a build, so it was not made (check-id {HOLDER_CHECK}).", self.rel);
        with_log_fault(Answer::refuse(text), log.end(outcome::STOPPED, self.now, Some(hold), &[]))
    }
}
