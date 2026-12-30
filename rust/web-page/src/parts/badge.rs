//! The small labels of a ticket: its status, its priority and its kind. One without a word is not drawn.

use leptos::prelude::*;

use crate::rules::hue::type_hue;

pub fn status(status: &str) -> impl IntoView {
    view! { <span class=format!("badge badge-status status-{status}")>{status.to_string()}</span> }
}

pub fn priority(priority: &str) -> impl IntoView {
    (!priority.is_empty()).then(|| view! { <span class=format!("badge badge-priority priority-{priority}")>{priority.to_string()}</span> })
}

pub fn kind(kind: &str) -> impl IntoView {
    (!kind.is_empty()).then(|| view! { <span class="badge badge-type" style=format!("--th: {};", type_hue(kind))>{kind.to_string()}</span> })
}
