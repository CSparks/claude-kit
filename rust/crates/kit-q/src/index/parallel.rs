//! The same work on many files at once: most of it waits for the disk.

use std::num::NonZeroUsize;
use std::sync::{Condvar, Mutex, PoisonError};
use std::thread;

const MOST_THREADS: usize = 8;
/// So many threads of [`map_behind`] work at once, whatever the number of callers.
const MOST_BEHIND: usize = 4;
/// Fewer items than this are not worth a thread of their own.
const LEAST_SHARE: usize = 32;

/// `work` of every item, in their order.
pub fn map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    map_as(MOST_THREADS, items, work, || {})
}

/// The same for long work of the processor, on few threads that let every other thread of the machine go first: the
/// service answers the kit's checks meanwhile. `work` must not call this again, for it could wait for itself.
pub fn map_behind<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    static LANES: Lanes = Lanes::of(MOST_BEHIND);
    let in_lane = |item: &T| {
        let _lane = LANES.enter();
        work(item)
    };
    map_as(MOST_BEHIND, items, in_lane, kit_base::quiet_work::step_back)
}

/// Lets a fixed number of threads through at a time.
struct Lanes {
    free: Mutex<usize>,
    left: Condvar,
}

struct Lane<'a>(&'a Lanes);

impl Lanes {
    const fn of(count: usize) -> Lanes {
        Lanes { free: Mutex::new(count), left: Condvar::new() }
    }

    fn enter(&self) -> Lane<'_> {
        let free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        *self.left.wait_while(free, |free| *free == 0).unwrap_or_else(PoisonError::into_inner) -= 1;
        Lane(self)
    }
}

impl Drop for Lane<'_> {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.left.notify_one();
    }
}

/// `begin` runs first on each of at most `most` threads.
fn map_as<T: Sync, R: Send>(most: usize, items: &[T], work: impl Fn(&T) -> R + Sync, begin: fn()) -> Vec<R> {
    let threads = thread::available_parallelism().map_or(1, NonZeroUsize::get).min(most);
    let share = items.len().div_ceil(threads).max(LEAST_SHARE);
    let work = &work;
    let one = move |part: &[T]| {
        begin();
        part.iter().map(work).collect::<Vec<R>>()
    };
    thread::scope(|scope| {
        let started: Vec<_> = items.chunks(share).map(|part| scope.spawn(move || one(part))).collect();
        started.into_iter().flat_map(|part| part.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn the_answers_keep_the_order_of_the_items() {
        let items: Vec<usize> = (0..1000).collect();
        assert_eq!(map(&items, |n| n * 2), items.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert_eq!(map(&[] as &[usize], |n| *n), Vec::<usize>::new());
    }

    #[test]
    fn two_callers_at_once_have_four_threads_at_work_and_a_panic_gives_its_place_back() {
        let items: Vec<usize> = (0..200).collect();
        let broken = std::panic::catch_unwind(|| map_behind(&items, |n| assert_ne!(n % 50, 7)));
        assert!(broken.is_err());
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let work = |n: &usize| {
            most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(1));
            now.fetch_sub(1, Ordering::SeqCst);
            *n
        };
        thread::scope(|scope| {
            let both = [scope.spawn(|| map_behind(&items, work)), scope.spawn(|| map_behind(&items, work))];
            both.into_iter().for_each(|one| assert_eq!(one.join().expect("no panic"), items));
        });
        assert!((1..=MOST_BEHIND).contains(&most.into_inner()));
    }
}
