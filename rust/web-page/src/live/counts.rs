//! The counts of the maintainer's questions, sent by the server at once and whenever a question or an answer is recorded. With
//! no stream there are none, and every screen still loads its own list. A browser gives one server only six connections, so a
//! page that is hidden or left gives its stream up, and has a new one when it is seen again.

use std::cell::RefCell;
use std::rc::Rc;

use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{EventSource, MessageEvent, VisibilityState};

use crate::server::types::Counts;

#[derive(Clone, Copy)]
pub struct LiveCounts(RwSignal<Option<Counts>>);

/// The one stream of the page, while it is seen.
struct Stream {
    told: Closure<dyn Fn(MessageEvent)>,
    open: RefCell<Option<EventSource>>,
}

impl Stream {
    fn open(&self) {
        let mut open = self.open.borrow_mut();
        if open.is_some() || document().visibility_state() != VisibilityState::Visible {
            return;
        }
        let Ok(stream) = EventSource::new("/api/questions/stream") else { return };
        // Without the listener the page has no counts, as without a stream.
        let _ = stream.add_event_listener_with_callback("counts", self.told.as_ref().unchecked_ref());
        *open = Some(stream);
    }

    fn close(&self) {
        if let Some(stream) = self.open.take() {
            stream.close();
        }
    }
}

impl LiveCounts {
    pub fn start() -> LiveCounts {
        let live = LiveCounts(RwSignal::new(None));
        let told = Closure::new(move |event: MessageEvent| {
            let counts = event.data().as_string().and_then(|text| serde_json::from_str(&text).ok());
            if counts.is_some() {
                live.0.set(counts);
            }
        });
        let stream = Rc::new(Stream { told, open: RefCell::new(None) });
        stream.open();
        let (seen, left, back) = (Rc::clone(&stream), Rc::clone(&stream), stream);
        // The listeners live as long as the page.
        let _ = window_event_listener(ev::visibilitychange, move |_| if document().visibility_state() == VisibilityState::Visible { seen.open() } else { seen.close() });
        let _ = window_event_listener(ev::pagehide, move |_| left.close());
        let _ = window_event_listener(ev::pageshow, move |_| back.open());
        live
    }

    pub fn get(self) -> Option<Counts> {
        self.0.get()
    }
}
