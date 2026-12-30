//! The one short message over the bottom of the page. A new one takes the place of the one before.

use std::time::Duration;

use leptos::prelude::*;

#[derive(Clone, Copy)]
pub struct Toast {
    pub text: RwSignal<Option<String>>,
    timer: StoredValue<Option<TimeoutHandle>>,
}

impl Toast {
    pub fn start() -> Toast {
        Toast { text: RwSignal::new(None), timer: StoredValue::new(None) }
    }

    fn put(self, text: Option<String>) {
        self.timer.update_value(|timer| {
            if let Some(timer) = timer.take() {
                timer.clear();
            }
        });
        self.text.set(text);
    }

    /// Shows it until the reader closes it.
    pub fn show(self, text: String) {
        self.put(Some(text));
    }

    pub fn show_for(self, text: String, time: Duration) {
        self.put(Some(text));
        self.timer.set_value(set_timeout_with_handle(move || self.text.set(None), time).ok());
    }

    pub fn close(self) {
        self.put(None);
    }
}
