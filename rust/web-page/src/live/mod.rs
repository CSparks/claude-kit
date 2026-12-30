//! What changes while the page is open, held once for every part of it.

pub mod changes;
pub mod counts;
pub mod loaded;
pub mod place;
pub mod storage;
pub mod tabs;
pub mod theme;
pub mod toast;
pub mod viewer;
pub mod write;

use std::time::Duration;

use leptos::prelude::*;

/// Sets it only when that changes it, so nothing is drawn again for nothing.
pub fn set_if_new<T: PartialEq + Send + Sync + 'static>(signal: RwSignal<T>, value: T) {
    if signal.with_untracked(|known| *known != value) {
        signal.set(value);
    }
}

/// Runs `act` after `wait`, unless the effect or the part that asked is gone by then.
pub fn after(wait: Duration, act: impl FnOnce() + 'static) {
    if let Ok(timer) = set_timeout_with_handle(act, wait) {
        on_cleanup(move || timer.clear());
    }
}
