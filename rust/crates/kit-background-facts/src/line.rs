//! The line all runs of the machine wait in. A process has as many workers as the machine has turns, and worker n runs a
//! job only while it holds the lock of turn n, so two services together run no more than one.

use std::collections::VecDeque;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use kit_base::private_dir::open_to_lock;

use crate::Job;

/// Runs that may go on at once, for the whole machine.
pub const AT_ONCE: usize = 2;

struct Line {
    waiting: VecDeque<Job>,
    busy: [bool; AT_ONCE],
}

static LINE: Mutex<Line> = Mutex::new(Line { waiting: VecDeque::new(), busy: [false; AT_ONCE] });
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
    let Some(worker) = line.busy.iter().position(|busy| !busy) else { return };
    line.busy[worker] = true;
    drop(line);
    if std::thread::Builder::new().name("background-fact".into()).spawn(move || work_off(worker)).is_err() {
        let mut line = self::line();
        line.busy[worker] = false;
        line.waiting.pop_back();
    }
}

fn next(worker: usize) -> Option<Job> {
    let mut line = line();
    let job = line.waiting.pop_front();
    line.busy[worker] = job.is_some();
    job
}

fn work_off(worker: usize) {
    while let Some(job) = next(worker) {
        let turn = open_to_lock(&turn_file(&job.dir, worker));
        // Without a lock the turns still hold within this process.
        let _held = turn.filter(|turn| turn.lock().is_ok());
        // The hook that panics is reported by the process's panic hook; the worker goes on.
        let _ = panic::catch_unwind(AssertUnwindSafe(|| job.run()));
    }
}
