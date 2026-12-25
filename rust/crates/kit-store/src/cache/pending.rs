//! The changes the watcher has noticed and the database does not hold yet. A query waits for them, within a limit, so
//! a hook never reads behind a change already noticed.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long a query waits for noticed changes before it reads what is there.
pub const WAIT_LIMIT_MS: u64 = 750;

static COUNT: Mutex<usize> = Mutex::new(0);
static DONE: Condvar = Condvar::new();

/// `changes` more are waiting to be read into the database.
pub fn noticed(changes: usize) {
    *COUNT.lock().unwrap_or_else(PoisonError::into_inner) += changes;
}

/// `changes` of those noticed have been dealt with, read or given up on.
pub fn done(changes: usize) {
    let mut count = COUNT.lock().unwrap_or_else(PoisonError::into_inner);
    *count = count.saturating_sub(changes);
    if *count == 0 {
        DONE.notify_all();
    }
}

/// Returns when nothing is waiting, or after the limit.
pub fn wait() {
    let until = Instant::now() + Duration::from_millis(WAIT_LIMIT_MS);
    let mut count = COUNT.lock().unwrap_or_else(PoisonError::into_inner);
    while *count > 0 {
        let Some(left) = until.checked_duration_since(Instant::now()) else { return };
        count = DONE.wait_timeout(count, left).unwrap_or_else(PoisonError::into_inner).0;
    }
}
