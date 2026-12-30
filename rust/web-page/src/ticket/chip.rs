//! A value beside a ticket. The id of an item opens it; a commit opens at the repository's web address, or is copied when there
//! is none; anything else is only shown.

use std::time::Duration;

use leptos::either::{Either, EitherOf3};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen_futures::JsFuture;

use crate::rules::chips::{kind_of, Kind};

const SHORT_HASH: usize = 10;
const COPIED: Duration = Duration::from_millis(1200);

fn commit(hash: String, remote: Option<&str>) -> impl IntoView {
    let short: String = hash.chars().take(SHORT_HASH).collect();
    if let Some(remote) = remote {
        let to = format!("{remote}/commit/{hash}");
        return Either::Left(view! { <a class="chip chip-commit" href=to target="_blank" rel="noreferrer" title=format!("View commit {hash}")>{short}</a> });
    }
    let is_copied = RwSignal::new(false);
    let title = format!("Copy {hash}");
    let copy = move |_| {
        let written = window().navigator().clipboard().write_text(&hash);
        spawn_local(async move {
            if JsFuture::from(written).await.is_ok() {
                // The reader may have left the ticket meanwhile, so nothing may be there to set.
                let _ = is_copied.try_set(true);
                let reset = move || {
                    let _ = is_copied.try_set(false);
                };
                set_timeout(reset, COPIED);
            }
        });
    };
    Either::Right(view! { <button type="button" class="chip chip-commit chip-copy" title=title on:click=copy>{move || if is_copied.get() { "copied".to_string() } else { short.clone() }}</button> })
}

pub fn chip(value: &str, key: &str, remote: Option<&str>) -> impl IntoView {
    let text = value.to_string();
    match kind_of(value) {
        Kind::Item => EitherOf3::A(view! { <a class="chip chip-item" href=format!("/p/{key}/t/{value}")>{text}</a> }),
        Kind::Commit => EitherOf3::B(commit(text, remote)),
        Kind::Text => EitherOf3::C(view! { <span class="chip chip-text">{text}</span> }),
    }
}
