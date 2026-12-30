//! The switcher between projects on a phone: a button that names the current one, and a sheet with the open projects over a box
//! to find another in. Pin and close leave the sheet open; choosing a project closes it.

use leptos::html;
use leptos::prelude::*;

use super::choices::choices;
use super::dropdown::close_from_outside;
use super::tab_bar::{keys, review_badge, tab_buttons};
use crate::live::tabs::ProjectTabs;
use crate::parts::hue_style;
use crate::parts::icons::{icon, CHEVRON};

const NONE_CHOSEN: &str = "Choose a project";
const NO_HUE: &str = "--h: var(--line);";

fn row(tabs: ProjectTabs, key: String, close: Callback<()>) -> impl IntoView {
    let (style, to, tab) = (hue_style(&key), format!("/p/{key}"), tabs.tab(key));
    view! {
        <div class=move || if tab.with(|tab| tab.is_active) { "srow active" } else { "srow" } style=style>
            <a class="slink" href=to on:click=move |_| close.run(())>
                <span class="dot"></span>
                <span class=move || if tab.with(|tab| tab.is_pinned) { "nm" } else { "nm loose" }>{move || tab.get().label}</span>
                {review_badge(tab)}
            </a>
            {tab_buttons(tabs, tab, false)}
        </div>
    }
}

#[component]
fn Sheet(button: NodeRef<html::Button>, #[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let tabs = expect_context::<ProjectTabs>();
    let sheet = NodeRef::<html::Div>::new();
    close_from_outside(move || vec![sheet.get_untracked().map(Into::into), button.get_untracked().map(Into::into)], move || on_close.run(()));
    let others = Signal::derive(move || {
        let open = keys(tabs);
        tabs.projects().into_iter().filter(|project| !open.contains(&project.key)).collect()
    });
    let choose = Callback::new(move |key: String| {
        tabs.open(&key);
        on_close.run(());
    });
    view! {
        <div class="sheet" node_ref=sheet role="dialog" aria-label="Projects">
            <div class="sh">"Open projects"</div>
            <For each=move || keys(tabs) key=String::clone let:key>{row(tabs, key, on_close)}</For>
            {move || keys(tabs).is_empty().then(|| view! { <div class="hint">"None open"</div> })}
            <div class="sh">"Add a project"</div>
            {choices(others, None, false, choose)}
        </div>
    }
}

#[component]
pub fn PhoneSwitcher() -> impl IntoView {
    let tabs = expect_context::<ProjectTabs>();
    let is_open = RwSignal::new(false);
    let button = NodeRef::<html::Button>::new();
    let current = move || tabs.tabs.with(|tabs| tabs.iter().find(|tab| tab.is_active).map(|tab| tab.label.clone())).unwrap_or_else(|| NONE_CHOSEN.to_string());
    view! {
        <div class="pswitch">
            <button
                type="button"
                node_ref=button
                class=move || if is_open.get() { "cur on" } else { "cur" }
                style=move || tabs.active.get().map_or_else(|| NO_HUE.to_string(), |key| hue_style(&key))
                aria-haspopup="dialog"
                aria-expanded=move || is_open.get().to_string()
                on:click=move |_| is_open.update(|is_open| *is_open = !*is_open)
            >
                <span class="dot"></span>
                <span class="cname">{current}</span>
                <span class="cnt">{move || format!("{} open", keys(tabs).len())}</span>
                {icon(CHEVRON)}
            </button>
        </div>
        <div class="pickwrap">{move || is_open.get().then(|| view! { <Sheet button on_close=move |()| is_open.set(false) /> })}</div>
    }
}
