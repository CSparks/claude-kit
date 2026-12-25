//! A step of git that goes on for minutes. It is never ended, for that would leave git's lock behind; it is told while it
//! lasts, to the sessions of every project, since they all wait for the one index of the data repo.

use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use kit_base::Env;
use serde_json::{json, Value};

use crate::state::State;
use crate::LONG_ENV;

const LONG: Duration = Duration::from_secs(5 * 60);
const LOOK_EVERY: Duration = Duration::from_secs(5);
const MS_PER_MINUTE: i64 = 60_000;

/// The step git is at, `None` between two.
#[derive(Clone, Default)]
pub struct Step(Arc<Mutex<Option<(String, Instant)>>>);

impl Step {
    fn set(&self, step: Option<(String, Instant)>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = step;
    }

    /// Runs `work` as the step `name`.
    pub fn during<T>(&self, name: &str, work: impl FnOnce() -> T) -> T {
        self.set(Some((name.to_string(), Instant::now())));
        let done = work();
        self.set(None);
        done
    }

    /// The step that has lasted for `long`.
    fn lasting(&self, long: Duration) -> Option<(String, Instant)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone().filter(|(_, began)| began.elapsed() >= long)
    }
}

pub fn long(env: &Env) -> Duration {
    env.get(LONG_ENV).and_then(|ms| ms.parse().ok()).map_or(LONG, Duration::from_millis)
}

/// Runs `work`, and beside it keeps in `state` which step has lasted for `long`; `tell` hears of each such step once.
pub fn watched<T>(state: &State, step: &Step, data: &str, long: Duration, tell: impl Fn(&str) + Send, work: impl FnOnce() -> T) -> T {
    let (over, ended) = channel::<()>();
    thread::scope(|scope| {
        scope.spawn(move || {
            let mut told = None;
            while ended.recv_timeout(LOOK_EVERY.min(long)) == Err(RecvTimeoutError::Timeout) {
                let lasting = step.lasting(long);
                let began = lasting.as_ref().map(|(_, began)| *began);
                if began == told {
                    continue;
                }
                told = began;
                let note = lasting.map(|(name, began)| {
                    let since = SystemTime::now().checked_sub(began.elapsed()).and_then(|at| at.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
                    json!({ "step": name, "since": i64::try_from(since.as_millis()).unwrap_or(0), "pid": std::process::id() })
                });
                state.note_waiting(note.as_ref());
                if let Some(note) = &note {
                    tell(&text(note, data, None));
                }
            }
            if told.is_some() {
                state.note_waiting(None);
            }
        });
        let done = work();
        drop(over);
        done
    })
}

/// What `note` is told as; with `now_ms`, for how long by then.
pub fn text(note: &Value, data: &str, now_ms: Option<i64>) -> String {
    let (step, pid, since) = (note["step"].as_str().unwrap_or("git"), &note["pid"], note["since"].as_i64().unwrap_or(0));
    let for_how_long = now_ms.map_or_else(|| "for minutes".to_string(), |now| format!("for {} minute(s)", (now - since).max(0) / MS_PER_MINUTE));
    format!(
        "[sync-data] the sync of {data} has been waiting {for_how_long} for one step: `{step}` (below process {pid}). Until it ends no project's store is committed or pushed. \
         Most likely a hook of the data repo, or a program git started, waits for an answer nobody sees. Look at what runs below process {pid} and end that program, not git: \
         a git ended in its middle leaves {data}/.git/index.lock, which has to be deleted by hand once no git runs there. The kit ends nothing by itself."
    )
}
