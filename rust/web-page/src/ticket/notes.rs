//! The notes of a ticket as entries, the latest shown and the earlier ones behind a button. A long entry is cut until opened.

use leptos::prelude::*;

use crate::parts::markdown::markdown;
use crate::rules::length;
use crate::rules::notes::{entries, Entry};

const CUT_OVER: usize = 420;
const LATEST: usize = 3;

fn entry(Entry { label, body }: Entry) -> impl IntoView {
    let is_long = length(&body) > CUT_OVER;
    let is_open = RwSignal::new(false);
    let more = move || view! { <button type="button" class="note-more" aria-expanded=move || is_open.get().to_string() on:click=move |_| is_open.update(|is_open| *is_open = !*is_open)>{move || if is_open.get() { "Show less" } else { "Show more" }}</button> };
    view! {
        <div class="note-entry">
            {(!label.is_empty()).then(|| view! { <div class="note-label">{label}</div> })}
            <div class=move || if is_long && !is_open.get() { "note-body folded" } else { "note-body" }>{markdown(&body, "")}</div>
            {is_long.then(more)}
        </div>
    }
}

pub fn notes(notes: &str) -> impl IntoView {
    let entries = StoredValue::new(entries(notes));
    let earlier = entries.with_value(Vec::len).saturating_sub(LATEST);
    let shows_all = RwSignal::new(false);
    let words = move || if shows_all.get() { "Show only the latest notes".to_string() } else { format!("Show {earlier} earlier notes") };
    let more = move || view! { <button type="button" class="note-more" aria-expanded=move || shows_all.get().to_string() on:click=move |_| shows_all.update(|shows_all| *shows_all = !*shows_all)>{words}</button> };
    let shown = move || {
        let from = if shows_all.get() { 0 } else { earlier };
        entries.with_value(|entries| entries.iter().cloned().enumerate().skip(from).collect::<Vec<_>>())
    };
    view! {
        <div class="notes-log">
            {(earlier > 0).then(more)}
            <For each=shown key=|(at, _)| *at let:one>{entry(one.1)}</For>
        </div>
    }
}
