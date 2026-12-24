//! What one shell call changed in its repo, worked out once per event for every hook that asks.
//!
//! [`before`] notes the call and takes a listing of the repo's files (path, size, time) in this process. [`after`] takes a
//! second one and compares. Git runs once, after the call, and only when a file outside the work store changed that no
//! Edit or Write accounts for. A call that only reads ([`Kind::Reader`]) costs nothing at either end.
//!
//! The calls of every session are held here while they run and for a while after, so a file that another call may have
//! changed is marked [`Written::shared`] and nobody is blamed for it.

mod calls;
mod codex;
mod compare;
mod gitlinks;
pub mod leads;
mod segments;
pub mod testing;
mod tree;

use std::sync::Arc;

use hook_core::Call;
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_store::turn_state::{state_dir, TurnStore};

pub use compare::{Changes, Gone, Written};
pub use gitlinks::Gitlink;
pub use leads::Kind;

/// Notes the call and lists its repo. Every hook of the event may ask; the first one does the work.
pub fn before(call: &Call) {
    if let Some(running) = calls::begin(call) {
        running.list(&call.env);
    }
}

/// What the call changed: `None` when nothing was noted before it (it only reads, has no repo and names no registry, or
/// the service started during it), an error when git could not answer.
pub fn after(call: &Call) -> Result<Option<Arc<Changes>>, String> {
    calls::end(call).map(|running| running.changes(call)).transpose()
}

/// The words after each `>` and `>>` of the call's command, as written.
pub fn redirect_targets(call: &Call) -> Vec<String> {
    let cut = segments::segments(call.payload.command(), calls::in_powershell(call));
    cut.into_iter().flat_map(|segment| segment.targets).collect()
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
