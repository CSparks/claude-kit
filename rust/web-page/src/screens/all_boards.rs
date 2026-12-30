//! Every project's board on one page, each behind its own heading. A board is asked for when it is first opened and stays from
//! then on; the browser keeps which ones are open.

use leptos::either::{Either, EitherOf3};
use leptos::prelude::*;

use super::kanban::column::{column, Lane};
use crate::live::loaded::Loaded;
use crate::live::storage;
use crate::parts::state;
use crate::rules::lanes::board;
use crate::rules::counted;
use crate::server;
use crate::server::types::Project;

const CLOSED: &str = "ck.all.collapsed.";
const YES: &str = "1";
const NO: &str = "0";
const NONE_DONE: &str = "No tickets";

fn lanes(project: Project) -> impl IntoView {
    let (key, name, priorities) = (StoredValue::new(project.key), project.display_name, project.priorities);
    let tickets = Loaded::new(move || async move { server::tickets(&key.get_value(), None).await });
    move || {
        if tickets.is_loading.get() {
            return EitherOf3::A(state::loading(format!("Loading {name}…")));
        }
        if let Some(message) = tickets.error.get() {
            return EitherOf3::B(state::error(message, Some(Callback::new(move |()| tickets.reload()))));
        }
        let lanes = tickets.data.with(|tickets| board(tickets.as_deref().unwrap_or_default(), &priorities, |ticket| ticket.status.clone()));
        let lane = |(lane, cards): (_, Vec<_>)| {
            column(Lane { lane, cards: Signal::stored(cards), key: key.get_value(), is_shown: Signal::stored(true), moves: None, none_done: NONE_DONE })
        };
        EitherOf3::C(view! { <div class="kb kb-all">{lanes.into_iter().map(lane).collect_view()}</div> })
    }
}

fn section(project: Project) -> impl IntoView {
    let kept = format!("{CLOSED}{}", project.key);
    let is_open = RwSignal::new(storage::read(&kept).is_some_and(|kept| kept != YES));
    let was_opened = Memo::new(move |before| is_open.get() || before.copied().unwrap_or(false));
    let toggle = move |_| {
        is_open.update(|is_open| *is_open = !*is_open);
        storage::keep(&kept, if is_open.get_untracked() { NO } else { YES });
    };
    let shown = project.clone();
    view! {
        <section class=move || if is_open.get() { "project-section" } else { "project-section is-collapsed" }>
            <button class="project-section-head" on:click=toggle aria-expanded=move || is_open.get().to_string()>
                <span class="project-section-caret" aria-hidden="true">{move || if is_open.get() { "▾" } else { "▸" }}</span>
                <span class="project-section-name">{project.display_name}</span>
                <span class="project-section-counts">
                    <span class="project-section-open">{format!("{} open", project.open_count)}</span>
                    {(project.review_count > 0).then(|| view! { <span class="project-section-review">{format!("{} waiting", project.review_count)}</span> })}
                </span>
            </button>
            {move || was_opened.get().then(|| view! { <div class="project-section-body" hidden=move || !is_open.get()>{lanes(shown.clone())}</div> })}
        </section>
    }
}

fn all(projects: Vec<Project>) -> impl IntoView {
    let sum = |count: fn(&Project) -> usize| projects.iter().map(count).sum::<usize>();
    let words = format!("{} · {} open · {} waiting on you", counted(projects.len(), "project"), sum(|project| project.open_count), sum(|project| project.review_count));
    let boards = if projects.is_empty() {
        Either::Left(view! { <div class="empty-state">"No projects adopted yet."</div> })
    } else {
        Either::Right(view! { <div class="all-boards-stack">{projects.into_iter().map(section).collect_view()}</div> })
    };
    view! {
        <div class="all-boards">
            <header class="page-header"><h1>"All boards"</h1><p class="page-sub">{words}</p></header>
            {boards}
        </div>
    }
}

#[component]
pub fn AllBoards() -> impl IntoView {
    let projects = Loaded::new(server::projects);
    state::first_answer(projects, "Loading all boards…", move || all(projects.data.get().unwrap_or_default()))
}
