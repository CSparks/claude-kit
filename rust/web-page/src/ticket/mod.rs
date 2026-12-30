//! The page of one ticket: its marks, its status and links, its text, its criteria, its activity and its notes. Every write
//! asks for the ticket again, so what stands here is what the store holds.

mod activity;
mod chip;
mod comment_form;
mod criteria;
pub mod new_form;
mod notes;
mod status;

use std::time::Duration;

use leptos::either::EitherOf4;
use leptos::prelude::*;

use crate::live::after;
use crate::live::loaded::Loaded;
use crate::live::place::Place;
use crate::live::viewer::Viewer;
use crate::parts::markdown::markdown;
use crate::parts::{badge, state};
use crate::rules::activity::merged;
use crate::server;
use crate::server::types::{Project, TicketDetail};

const FLASH_CLASS: &str = "anchor-flash";
const FLASH: Duration = Duration::from_millis(1600);

/// The ticket that a part of the page writes to.
#[derive(Clone, Copy)]
pub struct Target {
    project: Memo<Project>,
    id: StoredValue<String>,
    ticket: Loaded<TicketDetail>,
}

impl Target {
    fn key(self) -> String {
        self.project.with_untracked(|project| project.key.clone())
    }

    fn id(self) -> String {
        self.id.get_value()
    }

    fn reload(self) {
        self.ticket.reload();
    }
}

/// Brings the comment that the address names into view, with a short flash.
fn show_named(hash: &str) {
    let Some(comment) = hash.strip_prefix('#').and_then(|id| document().get_element_by_id(id)) else { return };
    let how = web_sys::ScrollIntoViewOptions::new();
    how.set_behavior(web_sys::ScrollBehavior::Smooth);
    how.set_block(web_sys::ScrollLogicalPosition::Center);
    comment.scroll_into_view_with_scroll_into_view_options(&how);
    // A plain class name is always taken.
    let _ = comment.class_list().add_1(FLASH_CLASS);
    after(FLASH, move || {
        let _ = comment.class_list().remove_1(FLASH_CLASS);
    });
}

fn head(target: Target, ticket: &TicketDetail) -> impl IntoView {
    let project = target.project;
    view! {
        <div class="crumb-row">
            <nav class="crumbs">
                <a href="/">"Waiting"</a>
                <span>"›"</span>
                <a href=format!("/p/{}", target.key())>{move || project.get().display_name}</a>
                <span>"›"</span>
                <span class="crumb-current">{target.id()}</span>
            </nav>
            <div class="detail-badges">
                {badge::status(&ticket.status)}
                {badge::priority(&ticket.priority)}
                {badge::kind(&ticket.kind)}
                {ticket.milestone.clone().map(|milestone| view! { <span class="detail-milestone">{milestone}</span> })}
            </div>
        </div>
        <header class="detail-header"><h1>{ticket.title.clone()}</h1></header>
    }
}

fn links(target: Target, ticket: &TicketDetail) -> impl IntoView {
    let row = |link: &server::types::TicketLink| {
        view! { <li><span class="link-rel">{link.rel.clone()}</span>{chip::chip(&link.to, &target.key(), ticket.remote_url.as_deref())}</li> }
    };
    (!ticket.links.is_empty()).then(|| view! { <ul class="link-list">{ticket.links.iter().map(row).collect_view()}</ul> })
}

fn whole(target: Target, ticket: TicketDetail) -> impl IntoView {
    let description = if ticket.description.is_empty() { None } else { Some(markdown(&ticket.description, "")) };
    let no_description = description.is_none().then(|| view! { <span class="muted">"No description."</span> });
    view! {
        <div class="ticket-detail page-col">
            {head(target, &ticket)}
            <div class="detail-stack">
                <section class="detail-section">{status::status_controls(target, ticket.status.clone())}</section>
                {links(target, &ticket)}
                <section class="detail-section">
                    <h2>"Description"</h2>
                    <div class="prose">{description}{no_description}</div>
                </section>
                <section class="detail-section">
                    <h2>"Acceptance criteria"</h2>
                    {criteria::criteria(target, ticket.acceptance_criteria)}
                    {criteria::new_criterion(target)}
                </section>
                <section class="detail-section">
                    <h2>"Activity"</h2>
                    {activity::activity(merged(ticket.history, ticket.comments))}
                    {comment_form::comment_form(target)}
                </section>
                {(!ticket.notes.is_empty()).then(|| view! { <section class="detail-section"><h2>"Notes"</h2>{notes::notes(&ticket.notes)}</section> })}
            </div>
        </div>
    }
}

#[component]
pub fn TicketPage(project: Memo<Project>, id: String) -> impl IntoView {
    let (place, viewer) = (expect_context::<Place>(), expect_context::<Viewer>());
    let id = StoredValue::new(id);
    let ticket = Loaded::new(move || {
        let (key, id, viewer) = (project.with_untracked(|project| project.key.clone()), id.get_value(), viewer.name());
        async move { server::ticket(&key, &id, &viewer).await }
    });
    let target = Target { project, id, ticket };
    Effect::new(move |_| {
        ticket.data.track();
        let (hash, is_loading) = (place.hash.get(), ticket.is_loading.get());
        if !hash.is_empty() && !is_loading {
            show_named(&hash);
        }
    });
    move || {
        if ticket.is_loading.get() {
            EitherOf4::A(state::loading("Loading the ticket…".to_string()))
        } else if let Some(message) = ticket.error.get() {
            EitherOf4::B(state::error(message, Some(Callback::new(move |()| ticket.reload()))))
        } else if let Some(ticket) = ticket.data.get() {
            EitherOf4::C(whole(target, ticket))
        } else {
            EitherOf4::D(state::error("Ticket not found".to_string(), None))
        }
    }
}
