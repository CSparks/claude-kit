//! The tool calls whose turn was stopped while they were judged, by `tool_use_id`. A client that stops waiting for an answer
//! names its call here, and an edit that waits for a build asks at each look. The word may come before the wait begins, or
//! for a call that never waits, so an id is kept for a while and then forgotten.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Longer than any call is judged.
const KEPT: Duration = Duration::from_secs(600);
const MOST_KEPT: usize = 1_000;

static STOPPED: Mutex<VecDeque<(Instant, String)>> = Mutex::new(VecDeque::new());

fn stopped() -> MutexGuard<'static, VecDeque<(Instant, String)>> {
    STOPPED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Nobody waits for the answer of the call `tool_use_id` any more.
pub fn note_stopped(tool_use_id: &str) {
    if tool_use_id.is_empty() {
        return;
    }
    let mut calls = stopped();
    while calls.len() >= MOST_KEPT || calls.front().is_some_and(|(at, _)| at.elapsed() >= KEPT) {
        calls.pop_front();
    }
    calls.push_back((Instant::now(), tool_use_id.to_string()));
}

pub(crate) fn is_stopped(tool_use_id: &str) -> bool {
    !tool_use_id.is_empty() && stopped().iter().any(|(_, id)| id == tool_use_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stopped_call_is_known_by_its_id_and_the_oldest_are_forgotten() {
        note_stopped("");
        note_stopped("first");
        assert!(is_stopped("first") && !is_stopped("second") && !is_stopped(""));
        (0..MOST_KEPT).for_each(|n| note_stopped(&format!("later-{n}")));
        assert!(!is_stopped("first") && is_stopped("later-0"));
        assert_eq!(stopped().len(), MOST_KEPT);
    }
}
