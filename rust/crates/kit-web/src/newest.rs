//! What is read from the folders of every project, where a single slow folder would hold up the whole page: the newest reading,
//! or after a second the one before it, while the new one goes on.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(1);
/// Readings kept, each under its own name; the page asks for far fewer.
const MOST_KEPT: usize = 64;

struct Reading<T> {
    last: Option<T>,
    begun: u64,
    ended: u64,
    /// The readings up to this one began before a write of this server and are no answer after it.
    outdated: u64,
}

impl<T: Clone> Reading<T> {
    fn before(&self) -> Option<T> {
        self.last.clone().filter(|_| self.ended > self.outdated)
    }
}

pub struct Newest<T> {
    readings: Mutex<HashMap<String, Reading<T>>>,
    ended: Condvar,
    patience: Duration,
}

impl<T> Default for Newest<T> {
    fn default() -> Newest<T> {
        Newest { readings: Mutex::default(), ended: Condvar::new(), patience: PATIENCE }
    }
}

/// Counts a reading as ended however it ends, so nobody waits for one that is gone.
struct Ending<T> {
    newest: Arc<Newest<T>>,
    name: String,
    value: Option<T>,
}

impl<T> Ending<T> {
    fn end_with(mut self, value: T) {
        self.value = Some(value);
    }
}

impl<T> Drop for Ending<T> {
    fn drop(&mut self) {
        if let Some(reading) = self.newest.lock().get_mut(&self.name) {
            let is_outdated = reading.ended <= reading.outdated;
            let before = reading.last.take().filter(|_| !is_outdated);
            reading.last = self.value.take().or(before);
            reading.ended += 1;
        }
        self.newest.ended.notify_all();
    }
}

impl<T> Newest<T> {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Reading<T>>> {
        self.readings.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Called after a write: whoever asks from now on gets a reading that holds it, however long that takes.
    pub fn outdate(&self) {
        for reading in self.lock().values_mut() {
            reading.outdated = reading.begun;
        }
    }
}

impl<T: Clone + Send + 'static> Newest<T> {
    /// What `read` gives, begun after this was called, so a change made before is in it. One reading of a name runs at a
    /// time and serves all who wait for it.
    pub fn get(self: &Arc<Newest<T>>, name: &str, read: impl Fn() -> T + Clone + Send + 'static) -> T {
        let until = Instant::now() + self.patience;
        let mut readings = self.lock();
        if readings.len() >= MOST_KEPT && !readings.contains_key(name) {
            drop(readings);
            return read();
        }
        let wanted = readings.entry(name.to_string()).or_insert(Reading { last: None, begun: 0, ended: 0, outdated: 0 }).begun + 1;
        while let Some(reading) = readings.get_mut(name) {
            if reading.ended >= wanted {
                match &reading.last {
                    Some(last) => return last.clone(),
                    None => break,
                }
            }
            if reading.begun == reading.ended {
                reading.begun += 1;
                let ending = Ending { newest: Arc::clone(self), name: name.to_string(), value: None };
                let read = read.clone();
                drop(readings);
                // A thread that cannot start drops its ending, which counts here as a reading that gave nothing.
                let _ = thread::Builder::new().name("web-reading".into()).spawn(move || ending.end_with(read()));
                readings = self.lock();
                continue;
            }
            let left = until.saturating_duration_since(Instant::now());
            readings = match reading.before() {
                Some(before) if left.is_zero() => return before,
                Some(_) => self.ended.wait_timeout(readings, left).unwrap_or_else(PoisonError::into_inner).0,
                None => self.ended.wait(readings).unwrap_or_else(PoisonError::into_inner),
            };
        }
        drop(readings);
        read()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc;

    use super::*;

    fn quick() -> Arc<Newest<u32>> {
        Arc::new(Newest { patience: Duration::from_millis(50), ..Newest::default() })
    }

    #[test]
    fn a_reading_that_takes_long_leaves_the_one_before_it() {
        let (newest, count) = (quick(), Arc::new(AtomicU32::new(0)));
        let (go, held) = mpsc::channel::<()>();
        let held = Arc::new(Mutex::new(held));
        let read = {
            let count = Arc::clone(&count);
            move || {
                let number = count.fetch_add(1, Ordering::SeqCst) + 1;
                if number > 1 {
                    held.lock().unwrap().recv().unwrap();
                }
                number
            }
        };
        assert_eq!(newest.get("a", read.clone()), 1);
        assert_eq!(newest.get("a", read.clone()), 1);
        assert_eq!(newest.get("a", read.clone()), 1, "the second reading still goes on");
        assert_eq!(count.load(Ordering::SeqCst), 2);
        go.send(()).unwrap();
        go.send(()).unwrap();
        assert!(newest.get("a", read) >= 2);
    }

    #[test]
    fn after_a_write_no_reading_from_before_it_is_an_answer() {
        let (newest, value) = (quick(), Arc::new(AtomicU32::new(1)));
        let slow = {
            let value = Arc::clone(&value);
            move || {
                let read = value.load(Ordering::SeqCst);
                thread::sleep(Duration::from_millis(200));
                read
            }
        };
        assert_eq!(newest.get("a", slow.clone()), 1);
        // This one leaves a reading under way that began before the write.
        assert_eq!(newest.get("a", slow.clone()), 1);
        value.store(2, Ordering::SeqCst);
        newest.outdate();
        assert_eq!(newest.get("a", slow), 2);
    }

    #[test]
    fn a_change_made_before_the_question_is_in_the_answer() {
        let (newest, value) = (Arc::new(Newest::default()), Arc::new(AtomicU32::new(0)));
        for number in 1..50 {
            value.store(number, Ordering::SeqCst);
            let value = Arc::clone(&value);
            assert_eq!(newest.get("a", move || value.load(Ordering::SeqCst)), number);
        }
    }

    #[test]
    fn a_reading_that_breaks_holds_nobody_up() {
        let (newest, count) = (quick(), Arc::new(AtomicU32::new(0)));
        let read = move || if count.fetch_add(1, Ordering::SeqCst) == 0 { panic!("broken on purpose") } else { 7 };
        assert_eq!(newest.get("a", read), 7);
    }
}
