//! What the browser keeps for this page. One that keeps nothing reads as empty, and the page works on.

use leptos::prelude::window;
use web_sys::Storage;

fn store() -> Option<Storage> {
    window().local_storage().ok().flatten()
}

pub fn read(name: &str) -> Option<String> {
    store()?.get_item(name).ok().flatten()
}

pub fn keep(name: &str, value: &str) {
    if let Some(store) = store() {
        // A full or closed store keeps nothing.
        let _ = store.set_item(name, value);
    }
}
