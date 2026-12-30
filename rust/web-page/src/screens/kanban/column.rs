//! One lane of a board: its name and count over its cards. Without `moves` it is a list to read.

use leptos::prelude::*;

use super::card::card;
use super::moves::Moves;
use crate::rules::lanes::{self, DONE};
use crate::server::types::Ticket;

const NO_TICKETS: &str = "No tickets";

pub struct Lane {
    pub lane: &'static lanes::Lane,
    pub cards: Signal<Vec<Ticket>>,
    /// The project of the cards.
    pub key: String,
    /// A narrow screen shows one lane.
    pub is_shown: Signal<bool>,
    pub moves: Option<Moves>,
    /// What an empty Done lane says.
    pub none_done: &'static str,
}

pub fn column(Lane { lane, cards, key, is_shown, moves, none_done }: Lane) -> impl IntoView {
    let status = lane.status;
    let is_over = move || moves.is_some_and(|moves| moves.is_over(status));
    let class = move || format!("panel kcol{}{}", if is_shown.get() { " show" } else { "" }, if is_over() { " over" } else { "" });
    let card_moves = moves.filter(|_| status != DONE);
    let none = if status == DONE { none_done } else { NO_TICKETS };
    let hover = move |event| moves.into_iter().for_each(|moves| moves.hover(&event, status));
    view! {
        <section
            class=class
            data-st=status
            aria-label=lane.label
            on:dragenter=hover
            on:dragover=hover
            on:dragleave=move |event| moves.into_iter().for_each(|moves| moves.leave(&event, status))
            on:drop=move |event| moves.into_iter().for_each(|moves| moves.land(&event, status))
        >
            <header class="kh">
                <i class=format!("mk {status}")></i>
                <h2>{lane.label}</h2>
                <span class="n">{move || cards.with(Vec::len)}</span>
            </header>
            <div class="kc">
                {move || cards.with(Vec::is_empty).then(|| view! { <div class="empty">{none}</div> })}
                <For each=move || cards.get() key=Ticket::clone let:ticket>{card(&key, ticket, status, card_moves)}</For>
            </div>
        </section>
    }
}
