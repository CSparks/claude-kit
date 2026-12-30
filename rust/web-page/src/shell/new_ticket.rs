//! The button in the head of a project that opens the form for a new ticket. A ticket that was made opens its page.

use leptos::prelude::*;

use crate::live::changes::Changes;
use crate::live::place::Place;
use crate::parts::icons::{icon, PLUS};
use crate::parts::modal::{modal_header, Modal};
use crate::server::types::Project;
use crate::ticket::new_form::new_ticket_form;

#[component]
pub fn NewTicketButton(project: Memo<Project>) -> impl IntoView {
    let (place, changes) = (expect_context::<Place>(), expect_context::<Changes>());
    let is_open = RwSignal::new(false);
    let close = Callback::new(move |()| is_open.set(false));
    let made = Callback::new(move |id: String| {
        is_open.set(false);
        changes.tell_projects();
        place.go(&format!("/p/{}/t/{id}", project.with_untracked(|project| project.key.clone())));
    });
    let dialog = move || {
        view! {
            <Modal size="medium" on_close=close>
                {modal_header(format!("New ticket in {}", project.get_untracked().display_name), close)}
                <div class="modal-content">{new_ticket_form(project.get_untracked(), made, close)}</div>
            </Modal>
        }
    };
    view! {
        <button type="button" class="btn" aria-label="New ticket" on:click=move |_| is_open.set(true)>
            {icon(PLUS)}
            <span class="lbl">"New ticket"</span>
        </button>
        {move || is_open.get().then(dialog)}
    }
}
