//! The start page: everything that waits on the maintainer, one panel for each project, the last active first. The first panels
//! show their newest items and the rest start closed.

use std::cmp::Reverse;

use leptos::either::{Either, EitherOf3};
use leptos::prelude::*;

use crate::live::counts::LiveCounts;
use crate::live::loaded::Loaded;
use crate::parts::{hue_style, state};
use crate::rules::chips::key_of;
use crate::rules::counted;
use crate::rules::lanes::REVIEW;
use crate::server;
use crate::server::types::{Project, WaitingGroup, WaitingItem};

const OPEN_PANELS: usize = 6;
const NEWEST: usize = 3;

fn row(WaitingItem { kind, id, title, text }: WaitingItem) -> impl IntoView {
    let review = id.filter(|_| kind == REVIEW);
    let marks = view! {
        <span class="mt">
            <span class=format!("kind {kind}")>{kind.clone()}</span>
            {review.clone().map(|id| view! { <span class="tid">{id}</span> })}
        </span>
    };
    match review {
        Some(id) => Either::Left(view! { <a class="row" href=format!("/p/{}/t/{id}", key_of(&id))>{marks}<span class="tt">{title.unwrap_or(text)}</span></a> }),
        None => Either::Right(view! { <div class="row">{marks}<span class="tt">{text}</span></div> }),
    }
}

fn panel(group: WaitingGroup, key: &str, starts_open: bool) -> impl IntoView {
    let WaitingGroup { project, label, items } = group;
    let (is_open, shows_all) = (RwSignal::new(starts_open), RwSignal::new(false));
    let (count, items, name) = (items.len(), StoredValue::new(items), label.clone());
    let more = move || {
        let words = move || if shows_all.get() { format!("Show the newest {NEWEST}") } else { format!("Show all {count}") };
        view! { <button type="button" class="showall" on:click=move |_| shows_all.update(|shows_all| *shows_all = !*shows_all)>{words}</button> }
    };
    let list = move || {
        let shown = move || items.with_value(|items| items.iter().take(if shows_all.get() { count } else { NEWEST }).cloned().map(row).collect_view());
        view! { <div class="list">{shown}</div> {(count > NEWEST).then(more)} }
    };
    view! {
        <section id=format!("waiting-{project}") class=move || if is_open.get() { "panel" } else { "panel shut" } style=hue_style(key)>
            <div class="ph">
                <button
                    type="button"
                    class="fold"
                    aria-expanded=move || is_open.get().to_string()
                    aria-label=move || format!("{} {name}", if is_open.get() { "Close" } else { "Open" })
                    on:click=move |_| is_open.update(|is_open| *is_open = !*is_open)
                >
                    {move || if is_open.get() { "▾" } else { "▸" }}
                </button>
                <h2><i class="dot"></i><a href=format!("/p/{key}")>{label}</a></h2>
                <span class="n">{count}</span>
            </div>
            {move || is_open.get().then(list)}
        </section>
    }
}

/// The key of the group's project; a project the list does not hold is read from the first id.
fn group_key(group: &WaitingGroup, project: Option<&Project>) -> String {
    let first = || group.items.iter().find_map(|item| item.id.as_deref()).map(|id| key_of(id).to_string());
    project.map(|project| project.key.clone()).or_else(first).unwrap_or_else(|| group.project.clone())
}

fn questions_line() -> impl IntoView {
    let counts = expect_context::<LiveCounts>();
    move || {
        counts.get().map(|counts| {
            let words = format!("{} not yet seen · {} still open", counted(counts.unseen, "answer"), counted(counts.open, "question"));
            let class = if counts.unseen > 0 { "questions-banner questions-banner--unseen" } else { "questions-banner" };
            view! { <a href="/questions" class=class><span class="questions-banner-title">"Your questions"</span><span class="questions-banner-counts">{words}</span></a> }
        })
    }
}

fn board(mut groups: Vec<WaitingGroup>, projects: &[Project]) -> impl IntoView {
    let project_of = |group: &WaitingGroup| projects.iter().find(|project| project.name == group.project);
    groups.sort_by_cached_key(|group| (Reverse(project_of(group).and_then(|project| project.last_activity.clone())), group.label.to_lowercase()));
    let items = groups.iter().map(|group| group.items.len()).sum();
    let words = format!("{} across {}", counted(items, "item"), counted(groups.len(), "project"));
    let panels = if groups.is_empty() {
        Either::Left(view! { <div class="empty-state">"Nothing is waiting on you. Inbox zero across every project."</div> })
    } else {
        let drawn = |(at, group): (usize, WaitingGroup)| {
            let key = group_key(&group, project_of(&group));
            panel(group, &key, at < OPEN_PANELS)
        };
        Either::Right(view! { <div class="home">{groups.into_iter().enumerate().map(drawn).collect_view()}</div> })
    };
    view! {
        <div class="hp page-col">
            {questions_line()}
            <header class="hhead">
                <h1>"Waiting on you"</h1>
                <p class="sub">{words}</p>
                <a class="all" href="/all">"All boards"</a>
            </header>
            {panels}
        </div>
    }
}

#[component]
pub fn Home() -> impl IntoView {
    let (waiting, projects) = (Loaded::new(server::waiting), Loaded::new(server::projects));
    move || {
        if waiting.is_loading.get() || projects.is_loading.get() {
            EitherOf3::A(state::loading("Loading the review board…".to_string()))
        } else if let Some(message) = waiting.error.get() {
            EitherOf3::B(state::error(message, Some(Callback::new(move |()| waiting.reload()))))
        } else {
            EitherOf3::C(board(waiting.data.get().unwrap_or_default(), &projects.data.get().unwrap_or_default()))
        }
    }
}
