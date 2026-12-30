//! A box to find a project in, and the projects it leaves, the last active first. The key of a project is never shown.

use std::cmp::Reverse;

use leptos::prelude::*;

use crate::live::tabs::ProjectTabs;
use crate::parts::icons::pin;
use crate::parts::{focused, hue_style, InputRef};
use crate::server::types::Project;

fn found(mut projects: Vec<Project>, words: &str) -> Vec<Project> {
    let words = words.trim().to_lowercase();
    projects.retain(|project| format!("{} {}", project.display_name, project.name).to_lowercase().contains(&words));
    projects.sort_by_cached_key(|project| (Reverse(project.last_activity.clone()), project.display_name.to_lowercase()));
    projects
}

/// `hint` stands under the box; with `takes_cursor` the reader can type at once.
pub fn choices(projects: Signal<Vec<Project>>, hint: Option<&'static str>, takes_cursor: bool, choose: Callback<String>) -> impl IntoView {
    let tabs = expect_context::<ProjectTabs>();
    let words = RwSignal::new(String::new());
    let find: InputRef = if takes_cursor { focused() } else { NodeRef::new() };
    let row = move |project: Project| {
        let key = StoredValue::new(project.key.clone());
        view! {
            <button type="button" class="it" style=hue_style(&project.key) on:click=move |_| choose.run(key.get_value())>
                <span class="dot"></span>
                <span class="nm">{project.display_name}</span>
                {move || key.with_value(|key| tabs.is_pinned(key)).then(|| view! { <span class="pinmark" title="Pinned">{pin(|| true)}</span> })}
                <small>{format!("{} open", project.open_count)}</small>
                {(project.review_count > 0).then(|| view! { <b class="badge">{project.review_count}</b> })}
            </button>
        }
    };
    let rows = move || {
        let rows = found(projects.get(), &words.get());
        let none = rows.is_empty().then(|| view! { <div class="hint">"No project matches"</div> });
        (rows.into_iter().map(row).collect_view(), none)
    };
    view! {
        <input class="pfind" placeholder="Find a project" aria-label="Find a project" autocomplete="off" node_ref=find on:input=move |event| words.set(event_target_value(&event)) />
        {hint.map(|hint| view! { <div class="hint">{hint}</div> })}
        <div class="plist">{rows}</div>
    }
}
