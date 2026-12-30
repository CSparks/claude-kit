//! The board of a project: four lanes side by side on a wide screen, and on a narrow one the lane that the address names under
//! four buttons. A card moves by drag, onto a lane or a button, or by its Move menu. Done lists what closed in the last day.

mod card;
pub mod column;
mod moves;

use leptos::prelude::*;

use crate::live::changes::Changes;
use crate::live::loaded::Loaded;
use crate::live::place::Place;
use crate::parts::modal::{modal_header, Modal};
use crate::parts::state::first_answer;
use crate::parts::toolbar::segmented;
use crate::parts::focused;
use crate::rules::lanes::{board, label, matches, ALL_TYPES, DONE_WINDOW_HOURS, LANES, REVIEW, TYPE_FILTERS};
use crate::server;
use crate::server::types::{Project, Ticket};
use column::{column, Lane};
use moves::Moves;

const LANE: &str = "lane";
const NONE_DONE: &str = "Nothing closed in the last day";

/// Asks why a card goes back to an earlier lane. The card stays where it was until the reader says so.
fn reason_dialog(moves: Moves, ticket: Ticket, to: &'static str) -> impl IntoView {
    let reason = RwSignal::new(String::new());
    let title = format!("Send {} back to {}?", ticket.id, label(to));
    let (cancel, ticket) = (Callback::new(move |()| moves.back.set(None)), StoredValue::new(ticket));
    let is_empty = move || reason.with(|reason| reason.trim().is_empty());
    let go = move |_| {
        moves.back.set(None);
        moves.write(ticket.get_value(), to, Some(reason.get_untracked().trim().to_string()));
    };
    view! {
        <Modal size="small" on_close=cancel>
            <div class="reason">
                {modal_header(title.clone(), cancel)}
                <div class="modal-content">
                    <label>
                        <span>"What needs to change"</span>
                        <textarea node_ref=focused() prop:value=reason on:input=move |event| reason.set(event_target_value(&event))></textarea>
                    </label>
                </div>
                <div class="modal-footer">
                    <button type="button" class="btn btn-secondary" on:click=move |_| cancel.run(())>"Cancel"</button>
                    <button type="button" class="btn btn-primary" disabled=is_empty on:click=go>"Move"</button>
                </div>
            </div>
        </Modal>
    }
}

fn lane_buttons(place: Place, moves: Moves, current: Memo<String>, count: impl Fn(usize) -> usize + Copy + Send + 'static) -> impl IntoView {
    let button = move |at: usize| {
        let lane = &LANES[at];
        let is_on = move || current.with(|current| current == lane.status);
        let class = move || [is_on().then_some("on"), moves.is_over(lane.status).then_some("over")].into_iter().flatten().collect::<Vec<_>>().join(" ");
        view! {
            <button
                type="button"
                data-st=lane.status
                class=class
                aria-pressed=move || is_on().to_string()
                on:click=move |_| place.set_params(&[(LANE, lane.status)])
                on:dragenter=move |event| moves.hover(&event, lane.status)
                on:dragover=move |event| moves.hover(&event, lane.status)
                on:dragleave=move |event| moves.leave(&event, lane.status)
                on:drop=move |event| moves.land(&event, lane.status)
            >
                <span>{lane.label}</span>
                <b class="c">{move || count(at)}</b>
            </button>
        }
    };
    view! { <div class="seg lanes">{(0..LANES.len()).map(button).collect_view()}</div> }
}

#[component]
pub fn Kanban(project: Memo<Project>) -> impl IntoView {
    let (place, changes) = (expect_context::<Place>(), expect_context::<Changes>());
    let key = project.with_untracked(|project| project.key.clone());
    let asked = StoredValue::new(key.clone());
    let tickets = Loaded::new(move || {
        changes.follow_focus();
        changes.follow_projects();
        async move { server::tickets(&asked.get_value(), Some(DONE_WINDOW_HOURS)).await }
    });
    let moves = Moves::new(key, tickets);
    let (kind, words) = (RwSignal::new(ALL_TYPES.to_string()), RwSignal::new(String::new()));
    let current = Memo::new(move |_| Some(place.param(LANE)).filter(|named| LANES.iter().any(|lane| lane.status == named)).unwrap_or_else(|| REVIEW.to_string()));
    let lanes = Memo::new(move |_| {
        let (kind, words) = (kind.get(), words.get());
        let is_shown = |ticket: &&Ticket| (kind == ALL_TYPES || ticket.kind == kind) && matches(ticket, &words);
        let shown: Vec<Ticket> = tickets.data.with(|tickets| tickets.iter().flatten().filter(is_shown).cloned().collect());
        project.with(|project| board(&shown, &project.priorities, |ticket| moves.lane_of(ticket)))
    });
    let count = move |at: usize| lanes.with(|lanes| lanes[at].1.len());
    let one = move |at: usize| {
        let lane = &LANES[at];
        let cards = Signal::derive(move || lanes.with(|lanes| lanes[at].1.clone()));
        let is_shown = Signal::derive(move || current.with(|current| current == lane.status));
        column(Lane { lane, cards, key: asked.get_value(), is_shown, moves: Some(moves), none_done: NONE_DONE })
    };
    first_answer(tickets, "Loading the board…", move || {
        view! {
            <div class="kbs">
                <div class="toolbar tool">
                    {segmented("Ticket type", &TYPE_FILTERS, kind.into(), Callback::new(move |picked| kind.set(picked)))}
                    <input type="search" placeholder="Find a ticket" aria-label="Find a ticket" prop:value=words on:input=move |event| words.set(event_target_value(&event)) />
                </div>
                {lane_buttons(place, moves, current, count)}
                <div class="kb">{(0..LANES.len()).map(one).collect_view()}</div>
                {move || moves.back.get().map(|(ticket, to)| reason_dialog(moves, ticket, to))}
            </div>
        }
    })
}
