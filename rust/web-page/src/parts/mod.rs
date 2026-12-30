//! The small pieces that several screens draw.

pub mod badge;
pub mod highlight;
pub mod icons;
pub mod markdown;
pub mod modal;
pub mod state;
pub mod toolbar;

use leptos::html;
use leptos::html::ElementType;
use leptos::prelude::*;
use leptos::tachys::html::node_ref::NodeRefContainer;
use leptos::web_sys::HtmlElement;
use wasm_bindgen::JsCast;

use crate::live::write::Write;
use crate::rules::hue;

/// Gives an element the colour of its project.
pub fn hue_style(key: &str) -> String {
    format!("--h: {};", hue::project_color(key))
}

/// Why the server refused a write, when it did.
pub fn refused(write: Write) -> impl IntoView {
    move || write.words().map(|words| view! { <div class="inline-error">{words}</div> })
}

/// A ref that puts the reader's cursor in its element as soon as it is on the page.
pub fn focused<E>() -> NodeRef<E>
where
    E: ElementType + 'static,
    E::Output: JsCast + AsRef<HtmlElement> + Clone + 'static,
    NodeRef<E>: NodeRefContainer<E>,
{
    let element = NodeRef::<E>::new();
    Effect::new(move |_| {
        if let Some(element) = element.get() {
            request_animation_frame(move || {
                // An element that cannot take the cursor is no fault of the reader.
                let _ = AsRef::<HtmlElement>::as_ref(&element).focus();
            });
        }
    });
    element
}

pub type InputRef = NodeRef<html::Input>;
