//! One run of something slow for all who can use its result, over events and sessions.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::Instant;

use crate::env::Env;

const MOST_KEPT: usize = 64;

struct Run<T> {
    began: Instant,
    result: OnceLock<T>,
}

/// The last run of each key.
pub struct SharedRuns<T> {
    last: LazyLock<Mutex<HashMap<String, Arc<Run<T>>>>>,
}

impl<T: Clone> SharedRuns<T> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> SharedRuns<T> {
        SharedRuns { last: LazyLock::new(Mutex::default) }
    }

    /// The result of a run that began after `need`: the last one, waited for if it still goes on, or else a new one by
    /// `make`. A run that began earlier may have missed what `need` stands for, so it is neither used nor waited for.
    /// When `make` panics, one of those who wait makes the result instead.
    pub fn get(&self, key: &str, need: Instant, make: impl FnOnce() -> T) -> T {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let run = match last.get(key).filter(|run| run.began > need) {
            Some(run) => Arc::clone(run),
            None => {
                if last.len() >= MOST_KEPT {
                    last.clear();
                }
                let run = Arc::new(Run { began: Instant::now(), result: OnceLock::new() });
                last.insert(key.to_string(), Arc::clone(&run));
                run
            }
        };
        drop(last);
        run.result.get_or_init(make).clone()
    }

    /// `get` for an event: the run began after the event did, so it saw all the event is about. Outside an event nothing
    /// is shared.
    pub fn for_event(&self, key: &str, env: &Env, make: impl FnOnce() -> T) -> T {
        match env.facts() {
            Some(event) => self.get(key, event.began, make),
            None => make(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::thread;

    #[test]
    fn those_who_needed_it_before_it_began_share_a_run_and_a_later_one_does_not_wait() {
        let runs: SharedRuns<&str> = SharedRuns::new();
        let made = AtomicUsize::new(0);
        let need = Instant::now();
        let (entered, inside) = mpsc::channel();
        let (release, held) = mpsc::channel::<()>();
        thread::scope(|scope| {
            let (runs, made) = (&runs, &made);
            let leader = scope.spawn(move || {
                runs.get("repo", need, || {
                    entered.send(()).unwrap();
                    held.recv().unwrap();
                    "first"
                })
            });
            inside.recv().unwrap();
            let followers: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(move || {
                        runs.get("repo", need, || {
                            made.fetch_add(1, Ordering::SeqCst);
                            "again"
                        })
                    })
                })
                .collect();
            assert_eq!(runs.get("other repo", need, || "other"), "other");
            release.send(()).unwrap();
            assert_eq!(leader.join().unwrap(), "first");
            followers.into_iter().for_each(|one| assert_eq!(one.join().unwrap(), "first"));
        });
        assert_eq!(made.into_inner(), 0);
        assert_eq!(runs.get("repo", need, || "again"), "first", "it still holds what was needed");
        assert_eq!(runs.get("repo", Instant::now(), || "second"), "second");
    }

    #[test]
    fn a_run_that_began_too_early_is_not_waited_for() {
        let runs: SharedRuns<&str> = SharedRuns::new();
        let (entered, inside) = mpsc::channel();
        let (release, held) = mpsc::channel::<()>();
        thread::scope(|scope| {
            let runs = &runs;
            let early = scope.spawn(move || {
                runs.get("repo", Instant::now(), || {
                    entered.send(()).unwrap();
                    held.recv().unwrap();
                    "early"
                })
            });
            inside.recv().unwrap();
            assert_eq!(runs.get("repo", Instant::now(), || "own"), "own", "answered while the early one is held");
            release.send(()).unwrap();
            assert_eq!(early.join().unwrap(), "early");
        });
    }

    #[test]
    fn a_run_that_panics_leaves_the_others_their_own() {
        let runs: SharedRuns<&str> = SharedRuns::new();
        let need = Instant::now();
        thread::scope(|scope| assert!(scope.spawn(|| runs.get("repo", need, || panic!("lost"))).join().is_err()));
        assert_eq!(runs.get("repo", need, || "own"), "own");
    }
}
