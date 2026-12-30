//! The settings of a project: the name its tab reads and whether the tab is pinned, and what its config holds, to read.

use leptos::either::Either;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use crate::live::changes::Changes;
use crate::live::tabs::ProjectTabs;
use crate::live::write::Write;
use crate::parts::badge;
use crate::server;
use crate::server::types::Project;

const LONGEST_NAME: &str = "48";

fn name_card(project: Memo<Project>) -> impl IntoView {
    let changes = expect_context::<Changes>();
    let (typed, is_saved, write) = (RwSignal::new(None::<String>), RwSignal::new(false), Write::new("save failed"));
    let name = move || typed.get().unwrap_or_else(|| project.get().display_name);
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        let (key, name) = (project.get_untracked().key, untrack(name).trim().to_string());
        is_saved.set(false);
        let saved = name.clone();
        let ask = async move { server::rename_project(&key, &name).await };
        write.run(ask, move |answer| {
            if answer.is_ok() {
                changes.tell_projects();
                typed.set(Some(saved));
                is_saved.set(true);
            }
        });
    };
    let type_name = move |event| {
        typed.set(Some(event_target_value(&event)));
        is_saved.set(false);
    };
    view! {
        <section class="sec">
            <h2>"Display title"</h2>
            <p>"What the tab and the page head read. Ticket ids keep their prefix."</p>
            <form class="title-form" on:submit=submit>
                <input type="text" aria-label="Display title" maxlength=LONGEST_NAME prop:value=name on:input=type_name />
                <button class="btn btn-primary" type="submit" disabled=move || write.is_running.get() || name().trim().is_empty()>{move || if write.is_running.get() { "Saving…" } else { "Save" }}</button>
            </form>
            {move || is_saved.get().then(|| view! { <p class="note" role="status">"Saved"</p> })}
            {move || write.words().map(|words| view! { <p class="note error" role="alert">{words}</p> })}
        </section>
    }
}

fn pin_card(project: Memo<Project>) -> impl IntoView {
    let tabs = expect_context::<ProjectTabs>();
    let is_pinned = Memo::new(move |_| tabs.is_pinned(&project.get().key));
    view! {
        <section class="sec">
            <h2>"Project tab"</h2>
            <p>"A pinned project's tab comes back after a refresh. An unpinned one stays open until you close it or refresh."</p>
            <button
                type="button"
                role="switch"
                aria-checked=move || is_pinned.get().to_string()
                class=move || if is_pinned.get() { "sw on" } else { "sw" }
                on:click=move |_| tabs.toggle_pin(&project.get_untracked().key)
            >
                <i></i>
                <b>{move || if is_pinned.get() { "Pinned" } else { "Not pinned" }}</b>
            </button>
        </section>
    }
}

/// One set of values of the project's config, each drawn as the tickets show it.
fn values_card<V: IntoView + 'static>(title: &'static str, about: &'static str, values: impl Fn() -> Vec<String> + Send + 'static, drawn: fn(&str) -> V) -> impl IntoView {
    let list = move || {
        let values = values();
        if values.is_empty() {
            Either::Left(view! { <p class="note">"None configured."</p> })
        } else {
            Either::Right(view! { <div class="chips">{values.iter().map(|value| drawn(value)).collect_view()}</div> })
        }
    };
    view! { <section class="sec"><h2>{title}</h2><p>{about}</p>{list}</section> }
}

#[component]
pub fn Settings(project: Memo<Project>) -> impl IntoView {
    view! {
        <div class="set page-col">
            {name_card(project)}
            {pin_card(project)}
            {values_card("Ticket types", "The kinds of ticket this project files, from its config.", move || project.get().types, |kind| badge::kind(kind).into_any())}
            {values_card("Priorities", "Highest first. The colored edge on a ticket row shows it.", move || project.get().priorities, |priority| badge::priority(priority).into_any())}
            <section class="sec">
                <h2>"Identity"</h2>
                <p>"Read only. Set when the project was adopted."</p>
                <div class="chips"><span class="chip mono">{move || project.get().name}</span></div>
            </section>
        </div>
    }
}
