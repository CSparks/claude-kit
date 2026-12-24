//! Runs work whose caller waits a limited time. Nothing can end a thread, so work past its time is left behind: it runs on,
//! nobody hears it, and it counts as abandoned until it ends.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum Unanswered {
    /// The time was up.
    TimedOut,
    /// It panicked with this text, or could not be started.
    Crashed(String),
}

#[derive(PartialEq)]
enum State {
    Running,
    Done,
    Abandoned,
}

/// Counts the work still running that nobody waits for.
#[derive(Clone, Debug, Default)]
pub struct Bounded {
    abandoned: Arc<AtomicUsize>,
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    let text = payload.downcast_ref::<&str>().map(|text| text.to_string()).or_else(|| payload.downcast_ref::<String>().cloned());
    text.unwrap_or_else(|| "a panic with no text".to_string())
}

impl Bounded {
    pub fn abandoned(&self) -> usize {
        self.abandoned.load(Ordering::SeqCst)
    }

    pub fn run<T: Send + 'static>(&self, name: &str, limit: Duration, work: impl FnOnce() -> T + Send + 'static) -> Result<T, Unanswered> {
        let (send, receive) = mpsc::sync_channel(1);
        let state = Arc::new(Mutex::new(State::Running));
        let (theirs, count) = (Arc::clone(&state), Arc::clone(&self.abandoned));
        let started = thread::Builder::new().name(name.to_string()).spawn(move || {
            let result = panic::catch_unwind(AssertUnwindSafe(work)).map_err(|payload| Unanswered::Crashed(panic_text(payload.as_ref())));
            let _ = send.send(result);
            let mut state = theirs.lock().unwrap_or_else(PoisonError::into_inner);
            if *state == State::Abandoned {
                count.fetch_sub(1, Ordering::SeqCst);
            }
            *state = State::Done;
        });
        if let Err(error) = started {
            return Err(Unanswered::Crashed(format!("could not start: {error}")));
        }
        if let Ok(result) = receive.recv_timeout(limit) {
            return result;
        }
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        if *state == State::Done {
            // It ended between the time running out and the lock.
            return receive.try_recv().unwrap_or(Err(Unanswered::TimedOut));
        }
        *state = State::Abandoned;
        self.abandoned.fetch_add(1, Ordering::SeqCst);
        Err(Unanswered::TimedOut)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn work_in_time_answers_and_a_panic_is_its_text() {
        let bounded = Bounded::default();
        assert_eq!(bounded.run("sum", LONG, || 2 + 2), Ok(4));
        let crashed: Result<(), _> = bounded.run("bad", LONG, || panic!("no {}", "luck"));
        assert_eq!(crashed, Err(Unanswered::Crashed("no luck".into())));
        assert_eq!(bounded.abandoned(), 0);
    }

    #[test]
    fn stuck_work_is_counted_until_it_ends() {
        let bounded = Bounded::default();
        let (release, held) = mpsc::channel::<()>();
        let started = Instant::now();
        assert_eq!(bounded.run("stuck", Duration::from_millis(30), move || held.recv().is_ok()), Err(Unanswered::TimedOut));
        assert!(started.elapsed() < LONG);
        assert_eq!(bounded.abandoned(), 1);
        release.send(()).unwrap();
        while bounded.abandoned() > 0 {
            assert!(started.elapsed() < LONG, "the count never fell");
            thread::yield_now();
        }
    }
}
