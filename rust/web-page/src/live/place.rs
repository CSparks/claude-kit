//! Where in the page the reader is: the address, which every link and the browser's own buttons move.

use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, UrlSearchParams};

use super::set_if_new;

#[derive(Clone, Copy)]
pub struct Place {
    path: RwSignal<String>,
    /// With its question mark, when there is one.
    search: RwSignal<String>,
    /// With its hash sign, when there is one.
    pub hash: RwSignal<String>,
}

fn now() -> [String; 3] {
    let at = location();
    [at.pathname(), at.search(), at.hash()].map(Result::unwrap_or_default)
}

fn decoded(part: &str) -> Option<String> {
    js_sys::decode_uri_component(part).ok().map(String::from)
}

impl Place {
    pub fn start() -> Place {
        let [path, search, hash] = now().map(RwSignal::new);
        let place = Place { path, search, hash };
        // Both listeners live as long as the page.
        let _ = window_event_listener(ev::popstate, move |_| place.read());
        let _ = window_event_listener(ev::click, move |event| place.follow(&event));
        place
    }

    fn read(self) {
        let [path, search, hash] = now();
        set_if_new(self.path, path);
        set_if_new(self.search, search);
        set_if_new(self.hash, hash);
    }

    /// Opens a link to a place of this page without loading the page again. A press that asks for a new window is left alone.
    fn follow(self, event: &web_sys::MouseEvent) {
        let is_plain = event.button() == 0 && !(event.meta_key() || event.ctrl_key() || event.shift_key() || event.alt_key());
        let pressed = event.target().and_then(|target| target.dyn_into::<Element>().ok());
        let link = pressed.and_then(|element| element.closest("a[href]").ok().flatten());
        let own = link.filter(|link| !link.has_attribute("target")).and_then(|link| link.get_attribute("href")).filter(|to| to.starts_with('/') && !to.starts_with("//"));
        if let Some(to) = own.filter(|_| is_plain && !event.default_prevented()) {
            event.prevent_default();
            self.go(&to);
        }
    }

    pub fn go(self, to: &str) {
        let is_here = now().concat() == to;
        self.move_to(to, is_here);
    }

    fn move_to(self, to: &str, in_place: bool) {
        let moved = window().history().and_then(|history| {
            let step = if in_place { web_sys::History::replace_state_with_url } else { web_sys::History::push_state_with_url };
            step(&history, &JsValue::NULL, "", Some(to))
        });
        if moved.is_err() {
            // The browser refused the step, so it loads the place.
            let _ = location().set_href(to);
        }
        self.read();
    }

    pub fn param(self, name: &str) -> String {
        let params = self.search.with(|search| UrlSearchParams::new_with_str(search));
        params.ok().and_then(|params| params.get(name)).unwrap_or_default()
    }

    /// Sets named values of the address in place; an empty value takes its name out.
    pub fn set_params(self, values: &[(&str, &str)]) {
        let Ok(params) = self.search.with_untracked(|search| UrlSearchParams::new_with_str(search)) else { return };
        for (name, value) in values {
            if value.is_empty() { params.delete(name) } else { params.set(name, value) }
        }
        let (path, search) = (self.path.get_untracked(), String::from(params.to_string()));
        self.move_to(&if search.is_empty() { path } else { format!("{path}?{search}") }, true);
    }

    /// The names in the path. One that cannot be read is empty.
    pub fn names(self) -> Vec<String> {
        self.path.with(|path| path.split('/').filter(|part| !part.is_empty()).map(|part| decoded(part).unwrap_or_default()).collect())
    }

    /// True when the reader is at `path` or, without `is_exact`, at a place under it.
    pub fn is_at(self, path: &str, is_exact: bool) -> bool {
        let (at, path) = (self.path.get().to_lowercase(), path.to_lowercase());
        let after = at.strip_prefix(&path);
        after.is_some_and(|rest| rest.trim_matches('/').is_empty() || (!is_exact && rest.starts_with('/')))
    }

    /// The project the place belongs to: its board, its settings and its tickets are all places of it.
    pub fn project(self) -> Option<String> {
        let names = self.names();
        (names.first().map(String::as_str) == Some("p")).then(|| names.into_iter().nth(1)).flatten().filter(|key| !key.is_empty())
    }
}
