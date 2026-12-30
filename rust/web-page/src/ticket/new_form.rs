//! The form for a new ticket. Its kinds and priorities are those of the project, so it offers none the server refuses; the
//! server gives the id.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use crate::live::write::Write;
use crate::parts::{focused, refused};
use crate::server::types::Project;
use crate::server::{self, Draft};

const USUAL_KIND: &str = "feature";
const USUAL_PRIORITY: &str = "medium";
const ROWS: &str = "4";

/// The options with the usual one chosen when the project knows it, else the first.
fn choice(options: Vec<String>, usual: &str) -> (Vec<String>, RwSignal<String>) {
    let options = if options.is_empty() { vec![usual.to_string()] } else { options };
    let chosen = options.iter().find(|option| *option == usual).unwrap_or(&options[0]).clone();
    (options, RwSignal::new(chosen))
}

fn select(name: &'static str, options: Vec<String>, chosen: RwSignal<String>) -> impl IntoView {
    let option = move |option: String| {
        let (value, own) = (option.clone(), option.clone());
        view! { <option value=value prop:selected=move || chosen.with(|chosen| *chosen == own)>{option}</option> }
    };
    view! {
        <label>
            <span>{name}</span>
            <select class="input" on:change=move |event| chosen.set(event_target_value(&event))>{options.into_iter().map(option).collect_view()}</select>
        </label>
    }
}

/// `made` gets the id of the new ticket.
pub fn new_ticket_form(project: Project, made: Callback<String>, cancel: Callback<()>) -> impl IntoView {
    let key = StoredValue::new(project.key);
    let (kinds, kind) = choice(project.types, USUAL_KIND);
    let (priorities, priority) = choice(project.priorities, USUAL_PRIORITY);
    let (title, description) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let write = Write::new("failed to create the ticket");
    let is_empty = move || title.with(|title| title.trim().is_empty());
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        let trimmed = |text: RwSignal<String>| text.get_untracked().trim().to_string();
        let draft = Draft { kind: kind.get_untracked(), title: trimmed(title), priority: priority.get_untracked(), description: trimmed(description) };
        if draft.title.is_empty() {
            return;
        }
        let ask = async move { server::new_ticket(&key.get_value(), &draft).await };
        write.run(ask, move |answer| {
            if let Ok(ticket) = answer {
                made.run(ticket.id);
            }
        });
    };
    view! {
        <form class="new-ticket-form" on:submit=submit>
            <div class="new-ticket-row">{select("Type", kinds, kind)}{select("Priority", priorities, priority)}</div>
            <label class="new-ticket-field">
                <span>"Title"</span>
                <input class="input" placeholder="Short imperative title" node_ref=focused() prop:value=title on:input=move |event| title.set(event_target_value(&event)) />
            </label>
            <label class="new-ticket-field">
                <span>"Description"</span>
                <textarea class="input" rows=ROWS placeholder="What and why (optional — fill it in on the ticket page)" prop:value=description on:input=move |event| description.set(event_target_value(&event))></textarea>
            </label>
            {refused(write)}
            <div class="new-ticket-actions">
                <button type="button" class="btn btn-secondary" on:click=move |_| cancel.run(()) disabled=write.is_running>"Cancel"</button>
                <button type="submit" class="btn btn-primary" disabled=move || write.is_running.get() || is_empty()>
                    {move || if write.is_running.get() { "Creating…" } else { "Create ticket" }}
                </button>
            </div>
        </form>
    }
}
