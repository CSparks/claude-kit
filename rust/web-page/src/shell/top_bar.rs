//! The top bar: the name of the kit, the three things that need the maintainer with a live count each, and the user menu. An
//! amber count needs attention; a quiet one is only told.

use leptos::prelude::*;

use super::dropdown::Dropdown;
use crate::live::changes::Changes;
use crate::live::counts::LiveCounts;
use crate::live::loaded::Loaded;
use crate::live::place::Place;
use crate::live::theme::{Theme, CHOICES};
use crate::live::viewer::Viewer;
use crate::parts::icons::{icon, MENTION, QUESTION, WAITING};
use crate::rules::lanes::REVIEW;
use crate::server;

#[derive(Clone, PartialEq)]
struct Badge {
    count: usize,
    words: &'static str,
    is_quiet: bool,
}

fn badge(count: usize, words: &'static str, is_quiet: bool) -> Option<Badge> {
    (count > 0).then_some(Badge { count, words, is_quiet })
}

fn top_link(to: &'static str, shape: &'static str, label: &'static str, count: impl Fn() -> Option<Badge> + Send + Sync + 'static) -> impl IntoView {
    let place = expect_context::<Place>();
    let is_on = Memo::new(move |_| place.is_at(to, to == "/"));
    let drawn = |badge: Badge| {
        view! { <span class=if badge.is_quiet { "badge quiet" } else { "badge" } aria-label=format!("{} {}", badge.count, badge.words)>{badge.count}</span> }
    };
    view! {
        <a href=to class=move || if is_on.get() { "att on" } else { "att" } aria-current=move || is_on.get().then_some("page")>
            {icon(shape)}
            <span class="lbl">{label}</span>
            {move || count().map(drawn)}
        </a>
    }
}

fn user_menu() -> impl IntoView {
    let (viewer, theme) = (expect_context::<Viewer>(), expect_context::<Theme>());
    let chip = move || {
        let first = move || viewer.name().chars().take(1).flat_map(char::to_uppercase).collect::<String>();
        view! { <span class="me"><b>{first}</b><span class="who">{move || viewer.name()}</span></span> }
    };
    let option = move |(choice, name): (&'static str, &'static str)| {
        view! {
            <label class="theme-option">
                <input type="radio" name="theme" value=choice prop:checked=move || theme.get() == choice on:change=move |_| theme.choose(choice) />
                {name}
            </label>
        }
    };
    view! {
        <Dropdown name="User menu" label=chip>
            <div class="settings-menu user-menu">
                <div class="settings-row">
                    <span class="settings-label">"Signed in as"</span>
                    <span class="settings-value">{move || if viewer.is_loading() { "…".to_string() } else { viewer.name() }}</span>
                </div>
                <div class="theme-group" role="radiogroup" aria-label="Theme">
                    <span class="settings-label">"Theme"</span>
                    {CHOICES.map(option).collect_view()}
                </div>
            </div>
        </Dropdown>
    }
}

#[component]
pub fn TopBar() -> impl IntoView {
    let (changes, counts) = (expect_context::<Changes>(), expect_context::<LiveCounts>());
    let waiting = Loaded::new(move || {
        changes.follow_focus();
        server::waiting()
    });
    let mentions = Loaded::new(move || {
        changes.follow_focus();
        changes.follow_mentions();
        server::mentions("")
    });
    let reviews = move || {
        let count = waiting.data.with(|groups| groups.iter().flatten().flat_map(|group| &group.items).filter(|item| item.kind == REVIEW).count());
        badge(count, "waiting", false)
    };
    let questions = move || counts.get().and_then(|counts| badge(counts.unseen, "unseen answers", false).or(badge(counts.open, "open questions", true)));
    let unread = move || badge(mentions.data.with(|mentions| mentions.as_ref().map_or(0, |mentions| mentions.unread_count)), "unread", false);
    view! {
        <header class="top">
            <a href="/" class="brand"><i></i><span>"claude-kit"</span></a>
            {top_link("/", WAITING, "Waiting", reviews)}
            {top_link("/questions", QUESTION, "Questions", questions)}
            {top_link("/mentions", MENTION, "Mentions", unread)}
            <div class="sp"></div>
            {user_menu()}
        </header>
    }
}
