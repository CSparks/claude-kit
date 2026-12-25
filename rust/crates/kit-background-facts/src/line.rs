//! The line all runs of the machine wait in. A process has as many workers as the machine has turns, and worker n runs a
//! job only while it holds the lock of turn n, so two services together run no more than one.
//!
//! A run that hangs past its limit is written off when the next one is put in line: another worker gets its turn, and it
//! ends, its answer kept, when it comes back after all.

use std::collections::VecDeque;
use std::fs::File;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use kit_base::private_dir::open_to_lock;
use kit_base::quiet_work::yield_to_others;

use crate::Job;

/// Runs that may go on at once, for the whole machine.
pub const AT_ONCE: usize = 2;
/// How far past its limit a run is when it is written off. Its programs end at the limit.
const MARGIN: Duration = Duration::from_secs(10);
/// Threads of written-off runs that may hang at once.
const MOST_HANGING: usize = 4;
/// How long a worker waits for its turn: longer than any fact's limit. After that the runs of this process go on without it.
const TURN_WAIT: Duration = Duration::from_secs(300);
const TURN_POLL: Duration = Duration::from_millis(50);

struct Turn {
    busy: bool,
    /// Raised when the worker is written off, by which it knows.
    worker: usize,
    /// When its run is written off, and the lock it holds until then.
    run: Option<(Instant, Option<File>)>,
}

struct Line {
    waiting: VecDeque<Job>,
    turns: [Turn; AT_ONCE],
    hanging: usize,
}

static LINE: Mutex<Line> = Mutex::new(Line { waiting: VecDeque::new(), turns: [const { Turn { busy: false, worker: 0, run: None } }; AT_ONCE], hanging: 0 });
static CLOSED: AtomicBool = AtomicBool::new(false);

fn line() -> MutexGuard<'static, Line> {
    LINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// For a process that ends with its answer: it starts no run, as none would come to its end.
pub fn close() {
    CLOSED.store(true, Ordering::Relaxed);
}

pub fn is_open() -> bool {
    !CLOSED.load(Ordering::Relaxed)
}

/// The file whose lock is turn `worker`, in the folder of the facts.
pub fn turn_file(dir: &str, worker: usize) -> String {
    format!("{dir}/turn-{worker}.lock")
}

/// Runs the job when its turn comes. One dropped here frees its fact.
pub(crate) fn wait_in_line(job: Job) {
    if !is_open() {
        return;
    }
    let mut line = line();
    line.waiting.push_back(job);
    line.write_off();
    let Some(at) = line.turns.iter().position(|turn| !turn.busy) else { return };
    line.turns[at].busy = true;
    let worker = line.turns[at].worker;
    drop(line);
    if std::thread::Builder::new().name("background-fact".into()).spawn(move || work_off(at, worker)).is_err() {
        let mut line = self::line();
        line.turns[at].busy = false;
        line.waiting.pop_back();
    }
}

impl Line {
    fn write_off(&mut self) {
        for turn in &mut self.turns {
            if self.hanging < MOST_HANGING && turn.run.as_ref().is_some_and(|(end, _)| Instant::now() > *end) {
                *turn = Turn { busy: false, worker: turn.worker + 1, run: None };
                self.hanging += 1;
            }
        }
    }
}

fn next(at: usize, worker: usize) -> Option<Job> {
    let mut line = line();
    if line.turns[at].worker != worker {
        line.hanging -= 1;
        return None;
    }
    let job = line.waiting.pop_front();
    line.turns[at].busy = job.is_some();
    line.turns[at].run = None;
    job
}

/// The lock of a turn, `None` when it cannot be had in time.
fn take_turn(file: &str, wait: Duration) -> Option<File> {
    let (turn, until) = (open_to_lock(file)?, Instant::now() + wait);
    while turn.try_lock().is_err() {
        if Instant::now() > until {
            return None;
        }
        std::thread::sleep(TURN_POLL);
    }
    Some(turn)
}

fn work_off(at: usize, worker: usize) {
    yield_to_others();
    while let Some(job) = next(at, worker) {
        // Without a lock the turns still hold within this process.
        let held = take_turn(&turn_file(&job.dir, at), TURN_WAIT);
        line().turns[at].run = Some((Instant::now() + job.limit + MARGIN, held));
        // The hook that panics is reported by the process's panic hook; the worker goes on.
        let _ = panic::catch_unwind(AssertUnwindSafe(|| job.run()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_another_process_never_gives_back_is_not_waited_for_without_end() {
        let file = std::env::temp_dir().join(format!("kit-facts-turn-{}.lock", std::process::id())).to_string_lossy().into_owned();
        let other = take_turn(&file, Duration::ZERO).expect("free");
        assert!(take_turn(&file, Duration::from_millis(120)).is_none());
        drop(other);
        assert!(take_turn(&file, Duration::ZERO).is_some());
        let _ = std::fs::remove_file(file);
    }
}
