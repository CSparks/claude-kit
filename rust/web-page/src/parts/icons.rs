//! Line icons. Each takes its size from the styles around it and its colour from the text.

use leptos::prelude::*;

const PIN: &str = r#"<path d="M14 3.5l6.5 6.5-3 .9-3.6 4.2.2 3.5-1.4.4-3.4-3.4-5.4 5.4-1-1 5.4-5.4L5.9 11l.4-1.4 3.5.2 4.2-3.6z"></path>"#;
pub const PLUS: &str = r#"<path d="M12 5v14M5 12h14"></path>"#;
pub const CLOSE: &str = r#"<path d="M6 6l12 12M18 6L6 18"></path>"#;
pub const CHEVRON: &str = r#"<path d="M6 9l6 6 6-6"></path>"#;
pub const WAITING: &str = r#"<circle cx="12" cy="12" r="9"></circle><path d="M12 7v5l3 2"></path>"#;
pub const QUESTION: &str = r#"<circle cx="12" cy="12" r="9"></circle><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .9-1 1.7"></path><path d="M12 17h.01"></path>"#;
pub const MENTION: &str = r#"<circle cx="12" cy="12" r="4"></circle><path d="M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8"></path>"#;

fn drawn(shape: &'static str, is_filled: impl Fn() -> bool + Send + 'static) -> impl IntoView {
    let fill = move || if is_filled() { "currentColor" } else { "none" };
    view! {
        <svg viewBox="0 0 24 24" fill=fill stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" inner_html=shape></svg>
    }
}

pub fn icon(shape: &'static str) -> impl IntoView {
    drawn(shape, || false)
}

/// The pin, filled while its project is pinned.
pub fn pin(is_on: impl Fn() -> bool + Send + 'static) -> impl IntoView {
    drawn(PIN, is_on)
}
