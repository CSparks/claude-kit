//! Bookkeeping that runs after its event is answered. The session's next event waits for it, so no prompt or call reads
//! an agent list older than the answer it follows; what that bookkeeping had to say goes with that next answer.

use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// A session's next event waits no longer than this for bookkeeping that hangs.
const MOST_WAIT: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Session {
    running: usize,
    said: String,
}

#[derive(Default)]
pub struct Later {
    sessions: Mutex<HashMap<String, Session>>,
    done: Condvar,
}

/// One piece of bookkeeping under way; dropping it lets the session's next event in.
pub struct Claim<'a> {
    later: &'a Later,
    session: String,
}

impl Later {
    fn held(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Taken before the answer is sent, so no later event of the session slips past it.
    pub fn claim(&self, session: &str) -> Claim<'_> {
        self.held().entry(session.to_string()).or_default().running += 1;
        Claim { later: self, session: session.to_string() }
    }

    /// Waits until nothing runs for `session`, and takes what was left to say.
    pub fn settle(&self, session: &str) -> String {
        let busy = |sessions: &mut HashMap<String, Session>| sessions.get(session).is_some_and(|one| one.running > 0);
        let (mut sessions, _) = self.done.wait_timeout_while(self.held(), MOST_WAIT, busy).unwrap_or_else(PoisonError::into_inner);
        sessions.get_mut(session).map(|one| std::mem::take(&mut one.said)).unwrap_or_default()
    }
}

impl Claim<'_> {
    pub fn say(&self, text: &str) {
        self.later.held().entry(self.session.clone()).or_default().said.push_str(text);
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if let Some(one) = self.later.held().get_mut(&self.session) {
            one.running = one.running.saturating_sub(1);
        }
        self.later.done.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn the_next_event_of_the_session_waits_for_the_bookkeeping_and_hears_it() {
        let later = Later::default();
        let written = AtomicBool::new(false);
        let claim = later.claim("s");
        assert_eq!(later.settle("other"), "", "another session is not held");
        std::thread::scope(|running| {
            let next = running.spawn(|| (later.settle("s"), written.load(Ordering::SeqCst)));
            std::thread::sleep(Duration::from_millis(50));
            written.store(true, Ordering::SeqCst);
            claim.say("RETIRE a1\n");
            drop(claim);
            assert_eq!(next.join().expect("joined"), ("RETIRE a1\n".to_string(), true));
        });
        assert_eq!(later.settle("s"), "", "said once");
    }
}
