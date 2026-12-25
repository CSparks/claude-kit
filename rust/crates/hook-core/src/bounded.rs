//! Runs work whose caller waits a limited time. Nothing can end a thread, so work past its time is left behind: it runs on,
//! nobody hears it, and it counts as abandoned until it ends.

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe, Location};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, Once, PoisonError};
use std::time::{Duration, Instant};

use crate::threads::Threads;

/// Folders kept of an absolute source path: those above them name the machine's user.
const PLACE_PARTS: usize = 3;

thread_local! {
    static PLACE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Work that panicked, or could not be started.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Crash {
    /// The panic's own words. They may quote a command or a file, so they stay on this machine.
    pub text: String,
    /// `file:line` in the source, "" when it never ran.
    pub place: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Unanswered {
    /// The time was up.
    TimedOut,
    Crashed(Crash),
}

fn place_of(at: &Location) -> String {
    let file = at.file().replace('\\', "/");
    let parts: Vec<&str> = file.split('/').collect();
    let absolute = file.starts_with('/') || file.contains(':');
    let kept = if absolute { &parts[parts.len().saturating_sub(PLACE_PARTS)..] } else { &parts[..] };
    format!("{}:{}", kept.join("/"), at.line())
}

/// Every panic leaves its place in its thread.
fn note_places() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let before = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            PLACE.set(info.location().map(place_of).unwrap_or_default());
            before(info);
        }));
    });
}

#[derive(PartialEq)]
enum State {
    Running,
    Done,
    Abandoned,
}

/// Runs the work, and counts what still runs with nobody waiting for it.
#[derive(Debug, Default)]
pub struct Bounded {
    threads: Threads,
    abandoned: Arc<AtomicUsize>,
}

/// Work that was started.
pub struct Started<T> {
    result: Receiver<Result<T, Unanswered>>,
    state: Arc<Mutex<State>>,
    abandoned: Arc<AtomicUsize>,
}

fn crash_of(payload: &(dyn std::any::Any + Send)) -> Unanswered {
    let text = payload.downcast_ref::<&str>().map(|text| text.to_string()).or_else(|| payload.downcast_ref::<String>().cloned());
    Unanswered::Crashed(Crash { text: text.unwrap_or_else(|| "a panic with no text".to_string()), place: PLACE.take() })
}

impl Bounded {
    pub fn abandoned(&self) -> usize {
        self.abandoned.load(Ordering::SeqCst)
    }

    /// Threads started so far for all the work.
    pub fn threads_started(&self) -> u64 {
        self.threads.started()
    }

    pub fn start<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> Started<T> {
        note_places();
        let (send, result) = mpsc::sync_channel(2);
        let state = Arc::new(Mutex::new(State::Running));
        let (theirs, count, unstarted) = (Arc::clone(&state), Arc::clone(&self.abandoned), send.clone());
        let started = self.threads.run(Box::new(move || {
            let result = panic::catch_unwind(AssertUnwindSafe(work)).map_err(|payload| crash_of(payload.as_ref()));
            let _ = send.send(result);
            let mut state = theirs.lock().unwrap_or_else(PoisonError::into_inner);
            if *state == State::Abandoned {
                count.fetch_sub(1, Ordering::SeqCst);
            }
            *state = State::Done;
        }));
        if let Err(error) = started {
            let _ = unstarted.send(Err(Unanswered::Crashed(Crash { text: format!("could not start: {error}"), ..Crash::default() })));
        }
        Started { result, state, abandoned: Arc::clone(&self.abandoned) }
    }

    pub fn run<T: Send + 'static>(&self, limit: Duration, work: impl FnOnce() -> T + Send + 'static) -> Result<T, Unanswered> {
        self.start(work).wait_until(Instant::now() + limit)
    }
}

impl<T> Started<T> {
    /// Its result. Work that has not ended at `deadline` is left behind; a result that is there counts, however late it is
    /// asked for.
    pub fn wait_until(self, deadline: Instant) -> Result<T, Unanswered> {
        if let Ok(result) = self.result.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            return result;
        }
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if *state == State::Done {
            // It ended between the time running out and the lock.
            return self.result.try_recv().unwrap_or(Err(Unanswered::TimedOut));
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
    fn work_in_time_answers_and_a_panic_is_its_text_and_place() {
        let bounded = Bounded::default();
        assert_eq!(bounded.run(LONG, || 2 + 2), Ok(4));
        let (crashed, line): (Result<(), _>, u32) = (bounded.run(LONG, || panic!("no {}", "luck")), line!());
        let Err(Unanswered::Crashed(crash)) = crashed else { panic!("{crashed:?}") };
        assert_eq!(crash.text, "no luck");
        assert!(crash.place.ends_with(&format!("hook-core/src/bounded.rs:{line}")), "{crash:?}");
        assert_eq!(bounded.abandoned(), 0);
    }

    #[test]
    fn stuck_work_is_counted_until_it_ends() {
        let bounded = Bounded::default();
        let (release, held) = mpsc::channel::<()>();
        let started = Instant::now();
        assert_eq!(bounded.run(Duration::from_millis(30), move || held.recv().is_ok()), Err(Unanswered::TimedOut));
        assert!(started.elapsed() < LONG);
        assert_eq!(bounded.abandoned(), 1);
        release.send(()).unwrap();
        while bounded.abandoned() > 0 {
            assert!(started.elapsed() < LONG, "the count never fell");
            std::thread::yield_now();
        }
    }
}
