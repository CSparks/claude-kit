//! One ticket on a board. Without `moves` it cannot be dragged and has no Move button.

use leptos::prelude::*;

use super::moves::Moves;
use crate::parts::badge;
use crate::rules::lanes::{marker, targets};
use crate::rules::time::ago;
use crate::server::types::Ticket;

pub fn card(key: &str, ticket: Ticket, lane: &'static str, moves: Option<Moves>) -> impl IntoView {
    let is_open = RwSignal::new(false);
    let marker = marker(&ticket.priority).map(str::to_string);
    let held = StoredValue::new(ticket.clone());
    let is_dragged = Memo::new(move |_| moves.is_some_and(|moves| held.with_value(|ticket| moves.is_dragged(&ticket.id))));
    let button = move || view! { <button type="button" class="mv" aria-expanded=move || is_open.get().to_string() on:click=move |_| is_open.update(|is_open| *is_open = !*is_open)>"Move"</button> };
    let pick = move |to: &'static str| {
        is_open.set(false);
        moves.into_iter().for_each(|moves| moves.ask(held.get_value(), to));
    };
    let menu = move || {
        let target = move |target: &'static crate::rules::lanes::Lane| view! { <button type="button" on:click=move |_| pick(target.status)>{target.label}</button> };
        view! { <div class="mvmenu">{targets(lane).into_iter().map(target).collect_view()}</div> }
    };
    view! {
        <article
            class=move || if is_dragged.get() { "kcard drag" } else { "kcard" }
            data-id=ticket.id.clone()
            draggable=moves.map(|_| "true")
            on:dragstart=move |event| moves.into_iter().for_each(|moves| held.with_value(|ticket| moves.lift(&event, &ticket.id)))
            on:dragend=move |_| moves.into_iter().for_each(Moves::end)
        >
            <span class=marker.as_ref().map_or_else(|| "pri".to_string(), |marker| format!("pri {marker}")) title=marker></span>
            <div class="kbody">
                <div class="mt">
                    <span class="tid">{ticket.id.clone()}</span>
                    {badge::kind(&ticket.kind)}
                    {ticket.closed_at.as_deref().map(|at| view! { <span class="age">{format!("closed {}", ago(at))}</span> })}
                    {moves.map(|_| button())}
                </div>
                <a class="tt" href=format!("/p/{key}/t/{}", ticket.id) draggable="false">{ticket.title}</a>
                {move || (moves.is_some() && is_open.get()).then(menu)}
            </div>
        </article>
    }
}
