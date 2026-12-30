//! The frame of every screen of one project: its name, its page tabs with their counts, and New ticket, over the page itself.

use leptos::either::{Either, EitherOf7};
use leptos::prelude::*;

use super::new_ticket::NewTicketButton;
use crate::live::changes::Changes;
use crate::live::counts::LiveCounts;
use crate::live::loaded::Loaded;
use crate::live::place::Place;
use crate::live::tabs::ProjectTabs;
use crate::parts::{hue_style, state};
use crate::screens::kanban::Kanban;
use crate::screens::mentions::Mentions;
use crate::screens::overview::Overview;
use crate::screens::questions::Questions;
use crate::screens::settings::Settings;
use crate::server::request::encoded;
use crate::server::types::Project;
use crate::server::{self, QuestionFilter};
use crate::ticket::TicketPage;

const LOADING_NAME: &str = "…";
const MISSING_NAME: &str = "Project not found";
/// The counts of every project come with a page of any size, so a small one is asked for.
const SMALL_PAGE: usize = 10;

#[derive(Clone, PartialEq)]
enum Page {
    Overview,
    Kanban,
    Questions,
    Mentions,
    Settings,
    Ticket(String),
    Unknown,
}

fn page(place: Place) -> Page {
    let names = place.names();
    match names.iter().skip(2).map(String::as_str).collect::<Vec<_>>()[..] {
        [] => Page::Overview,
        ["kanban"] => Page::Kanban,
        ["questions"] => Page::Questions,
        ["mentions"] => Page::Mentions,
        ["settings"] => Page::Settings,
        ["t", id] => Page::Ticket(id.to_string()),
        _ => Page::Unknown,
    }
}

/// One tab of the head; a count that is none, or zero for `hides_zero`, is not drawn.
fn page_tab(name: &'static str, to: Signal<String>, count: impl Fn() -> Option<usize> + Send + Sync + 'static) -> impl IntoView {
    let place = expect_context::<Place>();
    let is_on = Memo::new(move |_| to.with(|to| place.is_at(to.split('?').next().unwrap_or(to), name == "Overview")));
    view! {
        <a href=to class=move || is_on.get().then_some("on") aria-current=move || is_on.get().then_some("page")>
            <span>{name}</span>
            {move || count().map(|count| view! { <b class="badge dim">{count}</b> })}
        </a>
    }
}

fn page_tabs(project: Memo<Project>) -> impl IntoView {
    let (changes, live) = (expect_context::<Changes>(), expect_context::<LiveCounts>());
    let asked = Memo::new(move |_| live.get().map(|counts| (counts.open, counts.total)));
    let questions = Loaded::new(move || {
        asked.track();
        changes.follow_mentions();
        changes.follow_focus();
        async { server::questions(&QuestionFilter::default(), 1, SMALL_PAGE).await }
    });
    let mentions = Loaded::new(move || {
        changes.follow_mentions();
        changes.follow_focus();
        server::mentions("")
    });
    let open = move || {
        let name = project.get().name;
        questions.data.with(|view| view.as_ref()?.projects.iter().find(|project| project.name == name).map(|project| project.open)).filter(|open| *open > 0)
    };
    let unread = move || {
        let key = project.get().key;
        mentions.data.with(|view| view.as_ref()?.projects.iter().find(|project| project.key == key).map(|project| project.unread)).filter(|unread| *unread > 0)
    };
    let under = move |page: &'static str| Signal::derive(move || format!("/p/{}{page}", project.get().key));
    let to_questions = Signal::derive(move || format!("/p/{}/questions?project={}", project.get().key, encoded(&project.get().name)));
    view! {
        <nav class="ptabs" aria-label="Project pages">
            {page_tab("Overview", under(""), || None)}
            {page_tab("Kanban", under("/kanban"), move || Some(project.get().open_count))}
            {page_tab("Questions", to_questions, open)}
            {page_tab("Mentions", under("/mentions"), unread)}
            {page_tab("Settings", under("/settings"), || None)}
        </nav>
    }
}

fn head(project: Memo<Option<Project>>, key: Memo<String>, name: impl Fn() -> String + Send + 'static) -> impl IntoView {
    let is_known = Memo::new(move |_| project.with(Option::is_some));
    let known = Memo::new(move |_| project.get().unwrap_or_default());
    view! {
        <section class=move || if is_known.get() { "phead" } else { "phead bare" } style=move || hue_style(&key.get()) aria-label="Project">
            <h1>{name}</h1>
            {move || is_known.get().then(|| view! { <div class="acts"><NewTicketButton project=known /></div> {page_tabs(known)} })}
        </section>
    }
}

/// The page for the project with this key; it is drawn anew when the reader goes to another project.
fn body(at: Page, key: String, project: Memo<Project>) -> impl IntoView {
    match at {
        Page::Overview => EitherOf7::A(view! { <Overview project /> }),
        Page::Kanban => EitherOf7::B(view! { <Kanban project /> }),
        Page::Questions => EitherOf7::C(view! { <Questions fixed=Some(project.get_untracked().name) /> }),
        Page::Mentions => EitherOf7::D(view! { <Mentions fixed=Some(key) /> }),
        Page::Settings => EitherOf7::E(view! { <Settings project /> }),
        Page::Ticket(id) => EitherOf7::F(view! { <div class="main"><TicketPage project id /></div> }),
        Page::Unknown => EitherOf7::G(()),
    }
}

#[component]
pub fn ProjectFrame() -> impl IntoView {
    let (place, tabs) = (expect_context::<Place>(), expect_context::<ProjectTabs>());
    let asked = Memo::new(move |_| tabs.active.get().unwrap_or_default());
    let project = Memo::new(move |_| {
        let asked = asked.get().to_lowercase();
        tabs.list.with(|list| list.as_ref()?.iter().find(|project| project.key.to_lowercase() == asked).cloned())
    });
    let is_loaded = Memo::new(move |_| tabs.list.with(Option::is_some));
    let key = Memo::new(move |_| project.with(|project| project.as_ref().map(|project| project.key.clone())).unwrap_or_else(|| asked.get()));
    let name = move || match project.get() {
        Some(project) => project.display_name,
        None => if is_loaded.get() { MISSING_NAME } else { LOADING_NAME }.to_string(),
    };
    let known_key = Memo::new(move |_| project.with(|project| project.as_ref().map(|project| project.key.clone())));
    let known = Memo::new(move |_| project.get().unwrap_or_default());
    let at = Memo::new(move |_| page(place));
    let screen = move || match known_key.get() {
        Some(key) => Either::Left(body(at.get(), key, known)),
        None if is_loaded.get() => Either::Right(Either::Left(state::error("This project is not registered on this machine.".to_string(), None))),
        None => Either::Right(Either::Right(state::loading("Loading the project…".to_string()))),
    };
    view! {
        {head(project, key, name)}
        {screen}
    }
}
