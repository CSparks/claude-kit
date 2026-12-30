//! A button with a menu under it. Escape and a press outside close the menu; Escape gives the button the cursor back.

use leptos::prelude::*;
use leptos::{ev, html};

use crate::parts::modal::on_escape;

const MENU: &str = "user-menu";

/// True when the press was inside one of these elements.
pub fn is_inside(event: &web_sys::Event, elements: &[Option<web_sys::Element>]) -> bool {
    let pressed: Option<web_sys::Node> = event.target().and_then(|target| wasm_bindgen::JsCast::dyn_into(target).ok());
    elements.iter().flatten().any(|element| element.contains(pressed.as_ref()))
}

/// Calls `close` on Escape and on a press outside of the elements that `inside` names.
pub fn close_from_outside(inside: impl Fn() -> Vec<Option<web_sys::Element>> + 'static, close: impl Fn() + Copy + 'static) {
    on_escape(close);
    let listener = window_event_listener(ev::pointerdown, move |event| {
        if !is_inside(&event, &inside()) {
            close();
        }
    });
    on_cleanup(move || listener.remove());
}

#[component]
pub fn Dropdown(name: &'static str, #[prop(into)] label: ViewFn, children: ChildrenFn) -> impl IntoView {
    let is_open = RwSignal::new(false);
    let (root, button) = (NodeRef::<html::Div>::new(), NodeRef::<html::Button>::new());
    let focus_button = move || {
        if let Some(button) = button.get_untracked() {
            // It is on the page, so it takes the cursor.
            let _ = button.focus();
        }
    };
    on_escape(move || {
        if is_open.get_untracked() {
            is_open.set(false);
            focus_button();
        }
    });
    let listener = window_event_listener(ev::mousedown, move |event| {
        if is_open.get_untracked() && !is_inside(&event, &[root.get_untracked().map(Into::into)]) {
            is_open.set(false);
        }
    });
    on_cleanup(move || listener.remove());
    let children = StoredValue::new(children);
    let menu = move || is_open.get().then(|| view! { <div class="dropdown-menu dropdown-menu--right" id=MENU role="menu">{children.with_value(|children| children())}</div> });
    view! {
        <div class="dropdown" node_ref=root>
            <button
                type="button"
                node_ref=button
                class=move || if is_open.get() { "dropdown-trigger open" } else { "dropdown-trigger" }
                aria-haspopup="menu"
                aria-expanded=move || is_open.get().to_string()
                aria-controls=MENU
                aria-label=name
                on:click=move |_| is_open.update(|is_open| *is_open = !*is_open)
            >
                <span class="dropdown-label">{label.run()}</span>
                <span class="dropdown-caret" aria-hidden="true">"▾"</span>
            </button>
            {menu}
        </div>
    }
}
