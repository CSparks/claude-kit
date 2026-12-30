//! A dialog over the whole page. Escape, a press beside it and its cross all close it.

use leptos::portal::Portal;
use leptos::prelude::*;
use leptos::{ev, html};

const ESCAPE: &str = "Escape";

/// Calls `close` when the reader presses Escape, for as long as the part that asked is on the page.
pub fn on_escape(close: impl Fn() + 'static) {
    let listener = window_event_listener(ev::keydown, move |event| {
        if event.key() == ESCAPE {
            close();
        }
    });
    on_cleanup(move || listener.remove());
}

fn set_page_scroll(how: &str) {
    if let Some(body) = document().body() {
        // A plain style value is always taken.
        let _ = web_sys::HtmlElement::style(&body).set_property("overflow", how);
    }
}

/// `size` is `small` or `medium`. The dialog is on the page for as long as this is.
#[component]
pub fn Modal<V: IntoView + 'static>(size: &'static str, #[prop(into)] on_close: Callback<()>, children: TypedChildrenFn<V>) -> impl IntoView {
    let overlay = NodeRef::<html::Div>::new();
    on_escape(move || on_close.run(()));
    set_page_scroll("hidden");
    on_cleanup(|| set_page_scroll("unset"));
    let children = StoredValue::new(children.into_inner());
    let press = move |event: ev::MouseEvent| {
        if event.target() == event.current_target() {
            on_close.run(());
        }
    };
    view! {
        <Portal>
            <div class="modal-overlay" node_ref=overlay on:mousedown=press>
                <div class=format!("modal-container modal-{size}")>{children.with_value(|children| children())}</div>
            </div>
        </Portal>
    }
}

pub fn modal_header(title: String, on_close: Callback<()>) -> impl IntoView {
    view! {
        <div class="modal-header">
            <h2>{title}</h2>
            <button class="modal-close-btn" on:click=move |_| on_close.run(()) aria-label="Close modal">"×"</button>
        </div>
    }
}
