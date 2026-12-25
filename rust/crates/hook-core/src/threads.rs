//! Threads that are used again. Windows starts the threads of one process one after another, at about 60 microseconds each,
//! so a thread for every check of every event stands in line behind all the others.
//!
//! There is no most: a job never waits for a thread, so one that never ends takes nobody's place, and a job may wait for
//! another.

use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SendError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

/// How long a thread waits for its next job before it ends.
const IDLE_TIME: Duration = Duration::from_secs(10);

pub type Job = Box<dyn FnOnce() + Send>;

/// The threads without a job, by number, the last used at the end: it is the first used again, so the others can end.
type Idle = Mutex<Vec<(u64, Sender<Job>)>>;

#[derive(Debug, Default)]
pub struct Threads {
    idle: Arc<Idle>,
    started: AtomicU64,
}

fn locked(idle: &Idle) -> MutexGuard<'_, Vec<(u64, Sender<Job>)>> {
    idle.lock().unwrap_or_else(PoisonError::into_inner)
}

fn work(number: u64, first: Job, hand: &Sender<Job>, jobs: &Receiver<Job>, idle: &Idle) {
    let mut next = Some(first);
    while let Some(job) = next {
        job();
        locked(idle).push((number, hand.clone()));
        next = jobs.recv_timeout(IDLE_TIME).ok().or_else(|| {
            let mut idle = locked(idle);
            let own = idle.iter().position(|(one, _)| *one == number);
            match own {
                Some(at) => {
                    idle.remove(at);
                    None
                }
                // Somebody took it off the list just now, and the job is on its way.
                None => {
                    drop(idle);
                    jobs.recv().ok()
                }
            }
        });
    }
}

impl Threads {
    /// Runs `job` on a thread of its own. It must not panic.
    pub fn run(&self, job: Job) -> io::Result<()> {
        let waiting = locked(&self.idle).pop();
        let Some((_, hand)) = waiting else { return self.start(job) };
        match hand.send(job) {
            Ok(()) => Ok(()),
            Err(SendError(job)) => self.start(job),
        }
    }

    fn start(&self, job: Job) -> io::Result<()> {
        let number = self.started.fetch_add(1, Ordering::Relaxed);
        let idle = Arc::clone(&self.idle);
        let (hand, jobs) = mpsc::channel();
        thread::Builder::new().name("check".into()).spawn(move || work(number, job, &hand, &jobs, &idle)).map(drop)
    }

    /// Threads started so far.
    pub fn started(&self) -> u64 {
        self.started.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAIT: Duration = Duration::from_secs(20);

    #[test]
    fn a_thread_is_used_again_and_a_stuck_one_takes_no_place() {
        let threads = Threads::default();
        let (tell, hear) = mpsc::channel();
        let run = |threads: &Threads| {
            let tell = tell.clone();
            threads.run(Box::new(move || tell.send(thread::current().id()).unwrap())).unwrap();
            hear.recv_timeout(WAIT).unwrap()
        };
        let idle = |count: usize| {
            while locked(&threads.idle).len() < count {
                thread::yield_now();
            }
        };
        let first = run(&threads);
        idle(1);
        assert_eq!(run(&threads), first);
        idle(1);

        let (free, stuck) = mpsc::channel::<()>();
        let stuck = Arc::new(Mutex::new(stuck));
        for _ in 0..50 {
            let stuck = Arc::clone(&stuck);
            let wait = move || {
                let _ = stuck.lock().unwrap().recv();
            };
            threads.run(Box::new(wait)).unwrap();
        }
        assert_ne!(run(&threads), first, "the first is stuck");
        assert!((51..=52).contains(&threads.started()), "{}", threads.started());
        drop(free);
        idle(threads.started() as usize);
    }
}
