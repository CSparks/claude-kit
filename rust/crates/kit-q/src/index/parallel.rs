//! The same work on many files at once: most of it waits for the disk.

use std::num::NonZeroUsize;
use std::thread;

const MOST_THREADS: usize = 8;
/// Fewer items than this are not worth a thread of their own.
const LEAST_SHARE: usize = 32;

/// `work` of every item, in their order.
pub fn map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = thread::available_parallelism().map_or(1, NonZeroUsize::get).min(MOST_THREADS);
    let share = items.len().div_ceil(threads).max(LEAST_SHARE);
    let work = &work;
    thread::scope(|scope| {
        let started: Vec<_> = items.chunks(share).map(|part| scope.spawn(move || part.iter().map(work).collect::<Vec<R>>())).collect();
        started.into_iter().flat_map(|part| part.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_keep_the_order_of_the_items() {
        let items: Vec<usize> = (0..1000).collect();
        assert_eq!(map(&items, |n| n * 2), items.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert_eq!(map(&[] as &[usize], |n| *n), Vec::<usize>::new());
    }
}
