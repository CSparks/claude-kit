//! One reader of a file at a time. A caller waits its turn for a bounded time and then goes on without one, so a turn
//! that is never given back costs a late answer and hangs no hook.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, LazyLock, Mutex, PoisonError};
use std::time::Duration;

/// Past this many files the turns nobody holds or waits for are dropped.
const MOST_FILES: usize = 48;

#[derive(Default)]
struct Turn {
    is_taken: Mutex<bool>,
    freed: Condvar,
}

/// Held while a file is read; given back when dropped, a panic included.
pub struct Held(Arc<Turn>);

impl Drop for Held {
    fn drop(&mut self) {
        *self.0.is_taken.lock().unwrap_or_else(PoisonError::into_inner) = false;
        self.0.freed.notify_one();
    }
}

static TURNS: LazyLock<Mutex<HashMap<String, Arc<Turn>>>> = LazyLock::new(Mutex::default);

fn turn_at(path: &str) -> Arc<Turn> {
    let mut turns = TURNS.lock().unwrap_or_else(PoisonError::into_inner);
    if turns.len() >= MOST_FILES {
        turns.retain(|_, turn| Arc::strong_count(turn) > 1);
    }
    Arc::clone(turns.entry(path.to_string()).or_default())
}

/// The turn at `path`, `None` when it did not come free within `wait`.
pub fn take(path: &str, wait: Duration) -> Option<Held> {
    let turn = turn_at(path);
    let taken = turn.is_taken.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut taken, _) = turn.freed.wait_timeout_while(taken, wait, |taken| *taken).unwrap_or_else(PoisonError::into_inner);
    if *taken {
        return None;
    }
    *taken = true;
    drop(taken);
    Some(Held(turn))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn a_turn_is_given_back_when_its_holder_panics() {
        let died = std::thread::spawn(|| {
            let _held = take("panics", LONG);
            panic!("the holder dies");
        });
        assert!(died.join().is_err());
        assert!(take("panics", Duration::ZERO).is_some());
    }

    #[test]
    fn a_turn_never_given_back_is_waited_for_once_and_no_longer() {
        let wait = Duration::from_millis(50);
        std::mem::forget(take("lost", LONG));
        let started = Instant::now();
        assert!(take("lost", wait).is_none());
        assert!(started.elapsed() >= wait && started.elapsed() < LONG / 2);
        assert!(take("another file", Duration::ZERO).is_some());
    }
}
