//! What one shell call changed in its repo, worked out once per event for every hook that asks.
//!
//! [`before`] notes the call and takes a listing of the repo's files (path, size, time) in this process. [`after`] takes a
//! second one and compares. Which changed files are not committed is read from the index; git runs after the call only when
//! a file has the text the index holds, when one that is gone is not in it, or when the call committed. A call that only
//! reads ([`Kind::Reader`]) costs nothing at either end.
//!
//! The calls of every session are held here while they run and for a while after, so a file that another call may have
//! changed is marked [`Written::shared`] and nobody is blamed for it.

mod calls;
mod codex;
mod commits;
mod compare;
mod gitlinks;
pub mod leads;
mod read_note;
mod read_only;
mod segments;
mod variables;
pub mod testing;
mod tree;
mod unhooked;

pub use unhooked::drop_saved_elsewhere;

use std::sync::Arc;

use hook_core::Call;
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::paths::adopted;
use kit_store::frameworks::hand_writes::{note_unjudged, snapshot_slot};
use kit_store::turn_state::{state_dir, TurnStore};
use serde_json::json;

pub use compare::{Changes, Gone, Written};
pub use gitlinks::Gitlink;
pub use leads::Kind;
pub use read_note::read_note;
pub use read_only::{call_only_reads, only_reads};

/// Notes the call and lists its repo. Every hook of the event may ask; the first one does the work.
pub fn before(call: &Call) {
    if let Some(running) = calls::begin(call, false) {
        running.list(&call.env);
    }
}

/// What the call changed: `None` when nothing was noted before it (it only reads, has no repo and names no registry, or
/// is one for [`leave_lost`]), an error when git could not answer.
pub fn after(call: &Call) -> Result<Option<Arc<Changes>>, String> {
    calls::end(call).filter(|running| !running.lost).map(|running| running.changes(call)).transpose()
}

/// [`leave_unjudged`] for a call that ended here and began under another service, or under none: the records are in
/// memory. False for a call that was noted.
pub fn leave_lost(call: &Call) -> bool {
    calls::known(call).is_none() && calls::begin(call, true).is_some() && {
        calls::end(call);
        leave_unjudged(call)
    }
}

/// The call went on before its listing was done: only the times of its files tell what it changed.
pub fn before_is_late(call: &Call) {
    if let Some(running) = calls::known(call) {
        running.list_is_late();
    }
}

/// Nobody can say what the call changed. A commit then holds every source file no Edit or Write saved since, until
/// [`judged`]. False for a call that has no source to judge.
pub fn leave_unjudged(call: &Call) -> bool {
    let Some(running) = calls::known(call).filter(|running| running.kind == Kind::Unlisted && adopted(&running.root)) else { return false };
    let (turns, session, slot) = (turns_of(call), call.payload.session_id(), slot_of(call));
    let leave = || {
        turns.write(&running.root, &json!({ "failed": true, "ts": running.start_ms, "canWrite": true }), &slot);
        note_unjudged(&turns, &running.root, session, &slot, call.clock.now_ms);
    };
    running.leave_unjudged(leave, || turns.clear(&running.root, &slot));
    true
}

/// What the call changed is known and recorded.
pub fn judged(call: &Call) {
    if let Some(running) = calls::known(call) {
        running.judge(|| turns_of(call).clear(&running.root, &slot_of(call)));
    }
}

/// The name under which the call's own state and flags are kept.
pub fn slot_of(call: &Call) -> String {
    snapshot_slot(call.payload.session_id(), call.payload.tool_use_id())
}

/// The words after each `>` and `>>` of the call's command, as written.
pub fn redirect_targets(call: &Call) -> Vec<String> {
    let cut = segments::segments(call.payload.command(), calls::in_powershell(call));
    cut.into_iter().flat_map(|segment| segment.targets).map(|target| target.replace(segments::LITERAL, "$")).collect()
}

/// The call was refused, so it never ran.
pub fn forget(call: &Call) {
    calls::forget(call);
}

/// The turn state of the call's user.
pub fn turns_of(call: &Call) -> TurnStore {
    TurnStore { dir: state_dir(&call.env, user_id()), uid: user_id(), dry_run: is_gate_dry_run(&call.env) }
}

#[cfg(unix)]
fn user_id() -> Option<u32> {
    // SAFETY: getuid reads the process's user id and cannot fail.
    Some(unsafe { libc::getuid() })
}

#[cfg(not(unix))]
fn user_id() -> Option<u32> {
    None
}
