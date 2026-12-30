//! Light, dark, or whichever the system is. `index.html` sets the first one by the same rules, before anything is drawn.

use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, MediaQueryList};

use super::storage;

const KEY: &str = "kit:theme";
const DARK_QUERY: &str = "(prefers-color-scheme: dark)";
const LIGHT: &str = "light";
const DARK: &str = "dark";
const SYSTEM: &str = "system";
/// Each choice with its name.
pub const CHOICES: [(&str, &str); 3] = [(LIGHT, "Light"), (DARK, "Dark"), (SYSTEM, "System")];

#[derive(Clone, Copy)]
pub struct Theme(RwSignal<&'static str>);

fn kept() -> &'static str {
    let kept = storage::read(KEY).unwrap_or_default();
    CHOICES.iter().map(|(choice, _)| *choice).find(|choice| *choice == kept).unwrap_or(SYSTEM)
}

fn system() -> Option<MediaQueryList> {
    window().match_media(DARK_QUERY).ok().flatten()
}

fn apply(choice: &str) {
    let is_dark = || system().is_some_and(|query| query.matches());
    let theme = if choice == DARK || (choice == SYSTEM && is_dark()) { DARK } else { LIGHT };
    let page = document().document_element().and_then(|root| root.dyn_into::<HtmlElement>().ok());
    if let Some(page) = page {
        // Naming a value of an element cannot fail for a plain name.
        let _ = page.dataset().set("theme", theme);
    }
}

impl Theme {
    pub fn start() -> Theme {
        let theme = Theme(RwSignal::new(kept()));
        Effect::new(move |_| apply(theme.0.get()));
        if let Some(query) = system() {
            let follow = wasm_bindgen::closure::Closure::<dyn Fn()>::new(move || apply(theme.0.get_untracked()));
            if query.add_event_listener_with_callback("change", follow.as_ref().unchecked_ref()).is_ok() {
                // It lives as long as the page.
                follow.forget();
            }
        }
        theme
    }

    pub fn get(self) -> &'static str {
        self.0.get()
    }

    pub fn choose(self, choice: &'static str) {
        storage::keep(KEY, choice);
        self.0.set(choice);
    }
}
