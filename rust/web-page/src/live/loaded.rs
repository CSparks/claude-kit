//! An answer of the server that a part of the page shows, asked again when what it was asked with changes.

use std::future::Future;
use std::time::Duration;

use leptos::prelude::*;
use leptos::task::spawn_local;

use super::set_if_new;
use crate::server::request::Refusal;

const RETRY: Duration = Duration::from_secs(3);

pub struct Loaded<T: Send + Sync + 'static> {
    /// The newest answer; it stays while a newer one is asked for.
    pub data: RwSignal<Option<T>>,
    pub is_loading: RwSignal<bool>,
    pub error: RwSignal<Option<String>>,
    again: RwSignal<()>,
}

impl<T: Send + Sync + 'static> Clone for Loaded<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: Send + Sync + 'static> Copy for Loaded<T> {}

impl<T: Send + Sync + 'static> Loaded<T> {
    /// Every signal that `ask` reads before its request makes it ask again. A request that fails shows its error and is tried
    /// again by itself. Only the answer to the newest request counts.
    pub fn new<F: Future<Output = Result<T, Refusal>> + 'static>(ask: impl Fn() -> F + 'static) -> Loaded<T> {
        let loaded = Loaded { data: RwSignal::new(None), is_loading: RwSignal::new(true), error: RwSignal::new(None), again: RwSignal::new(()) };
        let (newest, is_retry) = (StoredValue::new(0_u32), StoredValue::new(false));
        Effect::new(move |_| {
            loaded.again.track();
            if !is_retry.get_value() {
                set_if_new(loaded.is_loading, true);
                set_if_new(loaded.error, None);
            }
            is_retry.set_value(false);
            newest.update_value(|run| *run += 1);
            let run = newest.get_value();
            let asked = ask();
            spawn_local(async move {
                let answer = asked.await;
                if newest.try_get_value() != Some(run) {
                    return;
                }
                match answer {
                    Ok(data) => {
                        loaded.data.set(Some(data));
                        set_if_new(loaded.error, None);
                    }
                    Err(refusal) => {
                        set_if_new(loaded.error, Some(refusal.message));
                        let retry = move || {
                            if newest.try_get_value() == Some(run) {
                                is_retry.set_value(true);
                                loaded.again.notify();
                            }
                        };
                        set_timeout(retry, RETRY);
                    }
                }
                set_if_new(loaded.is_loading, false);
            });
        });
        loaded
    }

    pub fn reload(self) {
        self.again.notify();
    }

    /// The words of the error while there is no answer to show in its place.
    pub fn first_error(self) -> Option<String> {
        self.data.with(Option::is_none).then(|| self.error.get()).flatten()
    }

    /// True until the first answer.
    pub fn is_first(self) -> bool {
        self.data.with(Option::is_none) && self.is_loading.get()
    }
}
