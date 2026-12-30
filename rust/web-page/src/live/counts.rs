//! The counts of the maintainer's questions, sent by the server at once and whenever a question or an answer is recorded. With
//! no stream there are none, and every screen still loads its own list.

use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{EventSource, MessageEvent};

use crate::server::types::Counts;

#[derive(Clone, Copy)]
pub struct LiveCounts(RwSignal<Option<Counts>>);

impl LiveCounts {
    pub fn start() -> LiveCounts {
        let live = LiveCounts(RwSignal::new(None));
        let Ok(stream) = EventSource::new("/api/questions/stream") else { return live };
        let told = Closure::<dyn Fn(MessageEvent)>::new(move |event: MessageEvent| {
            let counts = event.data().as_string().and_then(|text| serde_json::from_str(&text).ok());
            if counts.is_some() {
                live.0.set(counts);
            }
        });
        if stream.add_event_listener_with_callback("counts", told.as_ref().unchecked_ref()).is_ok() {
            // The stream lives as long as the page.
            told.forget();
        }
        live
    }

    pub fn get(self) -> Option<Counts> {
        self.0.get()
    }
}
