//! Moving cards from lane to lane. A card stands in its new lane while the write runs; one the server refuses goes back, and the
//! server's words stay until the reader closes them.

use std::collections::HashMap;
use std::time::Duration;

use leptos::ev::DragEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

use crate::live::changes::Changes;
use crate::live::loaded::Loaded;
use crate::live::set_if_new;
use crate::live::toast::Toast;
use crate::live::viewer::Viewer;
use crate::rules::lanes::{label, plan, Plan, DONE};
use crate::server;
use crate::server::types::Ticket;

const TOAST: Duration = Duration::from_secs(4);
const MOVE: &str = "move";

/// Where a card stands before the store says so.
#[derive(Clone)]
struct Placed {
    lane: &'static str,
    /// The write is done; the next answer of the server holds it.
    is_settled: bool,
}

#[derive(Clone, Copy)]
pub struct Moves {
    key: StoredValue<String>,
    tickets: Loaded<Vec<Ticket>>,
    placed: RwSignal<HashMap<String, Placed>>,
    /// The move back that waits for its reason.
    pub back: RwSignal<Option<(Ticket, &'static str)>>,
    dragged: RwSignal<Option<String>>,
    over: RwSignal<Option<&'static str>>,
    toast: Toast,
    viewer: Viewer,
    changes: Changes,
}

impl Moves {
    pub fn new(key: String, tickets: Loaded<Vec<Ticket>>) -> Moves {
        let moves = Moves {
            key: StoredValue::new(key),
            tickets,
            placed: RwSignal::new(HashMap::new()),
            back: RwSignal::new(None),
            dragged: RwSignal::new(None),
            over: RwSignal::new(None),
            toast: expect_context(),
            viewer: expect_context(),
            changes: expect_context(),
        };
        Effect::new(move |_| {
            tickets.data.track();
            if moves.placed.with_untracked(|placed| placed.values().any(|placed| placed.is_settled)) {
                moves.placed.update(|placed| placed.retain(|_, placed| !placed.is_settled));
            }
        });
        moves
    }

    pub fn lane_of(self, ticket: &Ticket) -> String {
        self.placed.with(|placed| placed.get(&ticket.id).map_or_else(|| ticket.status.clone(), |placed| placed.lane.to_string()))
    }

    /// Moves a card at once, or asks for the reason first.
    pub fn ask(self, ticket: Ticket, to: &'static str) {
        match plan(&untrack(|| self.lane_of(&ticket)), to) {
            Plan::Direct => self.write(ticket, to, None),
            Plan::WithReason => self.back.set(Some((ticket, to))),
            Plan::Nothing => {}
        }
    }

    pub fn write(self, ticket: Ticket, to: &'static str, reason: Option<String>) {
        // The reader may leave the board before the write ends, so a card that is gone is no fault.
        let place = move |id: &str, is_settled| {
            let _ = self.placed.try_update(|placed| placed.insert(id.to_string(), Placed { lane: to, is_settled }));
        };
        let (key, agent) = (self.key.get_value(), untrack(|| self.viewer.name()));
        place(&ticket.id, false);
        spawn_local(async move {
            match server::move_ticket(&key, &ticket.id, to, &agent, reason.as_deref()).await {
                Ok(_) => {
                    self.toast.show_for(format!("{} moved to {}", ticket.id, label(to)), TOAST);
                    place(&ticket.id, true);
                    self.changes.tell_projects();
                }
                Err(refusal) => {
                    let _ = self.placed.try_update(|placed| placed.remove(&ticket.id));
                    self.toast.show(refusal.message);
                    self.tickets.reload();
                }
            }
        });
    }

    pub fn is_dragged(self, id: &str) -> bool {
        self.dragged.with(|dragged| dragged.as_deref() == Some(id))
    }

    pub fn is_over(self, lane: &str) -> bool {
        self.over.with(|over| *over == Some(lane))
    }

    pub fn lift(self, event: &DragEvent, id: &str) {
        if let Some(carried) = event.data_transfer() {
            carried.set_effect_allowed(MOVE);
            // Without its text a drag still lands: the page holds the id itself.
            let _ = carried.set_data("text/plain", id);
        }
        self.dragged.set(Some(id.to_string()));
    }

    pub fn end(self) {
        set_if_new(self.dragged, None);
        set_if_new(self.over, None);
    }

    /// Lets a card land on this lane. Done takes none, and neither does a drag of something else.
    pub fn hover(self, event: &DragEvent, lane: &'static str) {
        if lane == DONE || self.dragged.with_untracked(Option::is_none) {
            return;
        }
        event.prevent_default();
        if let Some(carried) = event.data_transfer() {
            carried.set_drop_effect(MOVE);
        }
        set_if_new(self.over, Some(lane));
    }

    pub fn leave(self, event: &DragEvent, lane: &'static str) {
        let lane_box = event.current_target().and_then(|target| target.dyn_into::<web_sys::Node>().ok());
        let goes_to = event.related_target().and_then(|target| target.dyn_into::<web_sys::Node>().ok());
        let stays = goes_to.is_some() && lane_box.is_some_and(|lane_box| lane_box.contains(goes_to.as_ref()));
        if !stays && self.over.with_untracked(|over| *over == Some(lane)) {
            self.over.set(None);
        }
    }

    pub fn land(self, event: &DragEvent, lane: &'static str) {
        let Some(id) = self.dragged.get_untracked().filter(|_| lane != DONE) else { return };
        event.prevent_default();
        self.end();
        let ticket = self.tickets.data.with_untracked(|tickets| tickets.iter().flatten().find(|ticket| ticket.id == id).cloned());
        if let Some(ticket) = ticket {
            self.ask(ticket, lane);
        }
    }
}
