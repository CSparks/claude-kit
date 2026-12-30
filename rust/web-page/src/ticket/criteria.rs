//! The acceptance criteria of a ticket with a box to tick each, and the line that adds one. A box shows what the store holds,
//! so a tick that is refused leaves it as it was.

use leptos::either::Either;
use leptos::ev::{MouseEvent, SubmitEvent};
use leptos::prelude::*;

use super::Target;
use crate::live::write::Write;
use crate::parts::refused;
use crate::server;
use crate::server::types::Criterion;

/// The server's word when another writer changed the criteria first.
const STALE: &str = "stale_criterion";

pub fn criteria(target: Target, all: Vec<Criterion>) -> impl IntoView {
    let written: Vec<Criterion> = all.into_iter().filter(|criterion| !criterion.text.trim().is_empty()).collect();
    if written.is_empty() {
        return Either::Left(view! { <p class="muted">"No acceptance criteria yet."</p> });
    }
    let write = Write::new("failed to update the criterion");
    let progress = format!("{}/{} met", written.iter().filter(|criterion| criterion.checked).count(), written.len());
    let row = move |Criterion { index, text, checked }: Criterion| {
        let toggle = move |event: MouseEvent| {
            event.prevent_default();
            let ask = async move { server::set_criterion(&target.key(), &target.id(), index, !checked).await };
            write.run(ask, move |answer| {
                if answer.map_or_else(|refusal| refusal.code.as_deref() == Some(STALE), |_| true) {
                    target.reload();
                }
            });
        };
        view! {
            <li class=if checked { "ac-item checked" } else { "ac-item" }>
                <label>
                    <input type="checkbox" prop:checked=checked disabled=move || write.is_running.get() on:click=toggle />
                    <span>{text}</span>
                </label>
            </li>
        }
    };
    Either::Right(view! {
        <div class="ac-list">
            <div class="ac-progress">{progress}</div>
            <ul>{written.into_iter().map(row).collect_view()}</ul>
            {refused(write)}
        </div>
    })
}

pub fn new_criterion(target: Target) -> impl IntoView {
    let (text, write) = (RwSignal::new(String::new()), Write::new("failed to add the criterion"));
    let is_empty = move || text.with(|text| text.trim().is_empty());
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        let criterion = text.get_untracked().trim().to_string();
        if criterion.is_empty() {
            return;
        }
        let ask = async move { server::add_criterion(&target.key(), &target.id(), &criterion).await };
        write.run(ask, move |answer| {
            if answer.is_ok() {
                text.set(String::new());
                target.reload();
            }
        });
    };
    view! {
        <form class="criterion-form" on:submit=submit>
            <input class="input criterion-input" placeholder="Add a criterion — one checkable observation" prop:value=text on:input=move |event| text.set(event_target_value(&event)) />
            <button type="submit" class="btn btn-secondary" disabled=move || write.is_running.get() || is_empty()>
                {move || if write.is_running.get() { "Adding…" } else { "Add" }}
            </button>
            {refused(write)}
        </form>
    }
}
