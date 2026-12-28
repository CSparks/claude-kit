//! The changes the watcher has noticed and the database does not hold yet. A query waits for them, within a limit, so
//! a hook never reads behind a change already noticed. After a refresh that failed no query is answered: the database is
//! behind, and nobody knows by what.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use kit_base::Env;

use super::Unavailable;

/// How long a query waits for noticed changes before it reads what is there.
pub const WAIT_LIMIT_MS: u64 = 750;

struct Due {
    changes: usize,
    failure: Option<String>,
}

static DUE: Mutex<Due> = Mutex::new(Due { changes: 0, failure: None });
static DONE: Condvar = Condvar::new();

fn due() -> MutexGuard<'static, Due> {
    DUE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `changes` more are waiting to be read into the database.
pub fn noticed(changes: usize) {
    due().changes += changes;
}

/// `changes` of those noticed have been tried.
pub fn done(changes: usize) {
    let mut due = due();
    due.changes = due.changes.saturating_sub(changes);
    if due.changes == 0 {
        DONE.notify_all();
    }
}

/// How the last refresh ended: `None` when it read all that was due.
pub fn failed(why: Option<String>) {
    due().failure = why;
}

/// Has the event wait, once, before its first query. When changes are still waiting after that, [`read_behind`] says so.
pub(super) fn settle(env: &Env) -> Result<(), Unavailable> {
    if !env.timed("any.store-wait", || env.once("cache-wait", "", |_| wait())).map_err(Unavailable)? {
        behind(env).store(true, Ordering::Relaxed);
    }
    Ok(())
}

fn behind(env: &Env) -> Arc<AtomicBool> {
    env.once("cache-behind", "", |_| Arc::default())
}

/// True when a query of this event was answered though changes already noticed were not read yet.
pub fn read_behind(env: &Env) -> bool {
    behind(env).load(Ordering::Relaxed)
}

/// True when nothing is waiting, false when something still is after the limit. Fails with the reason while the last
/// refresh has failed.
fn wait() -> Result<bool, String> {
    let until = Instant::now() + Duration::from_millis(WAIT_LIMIT_MS);
    let mut now = due();
    while now.changes > 0 && now.failure.is_none() {
        let Some(left) = until.checked_duration_since(Instant::now()) else { break };
        now = DONE.wait_timeout(now, left).unwrap_or_else(PoisonError::into_inner).0;
    }
    now.failure.clone().map_or(Ok(now.changes == 0), Err)
}
