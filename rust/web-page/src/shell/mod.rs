//! The frame around every screen: the top bar, the tabs of the open projects, the head of a project, and the screen that the
//! address names.

mod choices;
mod dropdown;
mod new_ticket;
mod phone;
mod project;
mod tab_bar;
mod top_bar;

use leptos::either::EitherOf5;
use leptos::prelude::*;

use crate::live::changes::Changes;
use crate::live::counts::LiveCounts;
use crate::live::place::Place;
use crate::live::tabs::ProjectTabs;
use crate::live::theme::Theme;
use crate::live::toast::Toast;
use crate::live::viewer::Viewer;
use crate::parts::icons::{icon, CLOSE};
use crate::screens::all_boards::AllBoards;
use crate::screens::home::Home;
use crate::screens::mentions::Mentions;
use crate::screens::questions::Questions;

#[derive(Clone, PartialEq)]
enum Screen {
    Home,
    AllBoards,
    Questions,
    Mentions,
    Project,
    Unknown,
}

fn screen(place: Place) -> Screen {
    let names = place.names();
    match names.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => Screen::Home,
        ["all"] => Screen::AllBoards,
        ["questions"] => Screen::Questions,
        ["mentions"] => Screen::Mentions,
        ["p", _, ..] => Screen::Project,
        _ => Screen::Unknown,
    }
}

fn toast_view(toast: Toast) -> impl IntoView {
    let shown = move |text: String| {
        view! {
            <div class="toast" role="status">
                <span>{text}</span>
                <button type="button" class="tx" aria-label="Dismiss" on:click=move |_| toast.close()>{icon(CLOSE)}</button>
            </div>
        }
    };
    move || toast.text.get().map(shown)
}

#[component]
pub fn App() -> impl IntoView {
    let (place, changes, toast) = (Place::start(), Changes::start(), Toast::start());
    provide_context(place);
    provide_context(changes);
    provide_context(toast);
    provide_context(LiveCounts::start());
    provide_context(Theme::start());
    provide_context(Viewer::start());
    provide_context(ProjectTabs::start(place, changes));
    let at = Memo::new(move |_| screen(place));
    let body = move || match at.get() {
        Screen::Home => EitherOf5::A(view! { <Home /> }),
        Screen::AllBoards => EitherOf5::B(view! { <div class="main main--wide"><AllBoards /></div> }),
        Screen::Questions => EitherOf5::C(view! { <Questions fixed=None /> }),
        Screen::Mentions => EitherOf5::D(view! { <Mentions fixed=None /> }),
        Screen::Project => EitherOf5::E(Some(view! { <project::ProjectFrame /> })),
        Screen::Unknown => EitherOf5::E(None),
    };
    view! {
        <div class="app">
            <top_bar::TopBar />
            <tab_bar::TabBar />
            <phone::PhoneSwitcher />
            <main class="body">{body}</main>
            {toast_view(toast)}
        </div>
    }
}
