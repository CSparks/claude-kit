//! The open projects as folder tabs, and the button that opens another. On a phone the styles hide it, and the switcher stands
//! in its place.

use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::choices::choices;
use super::dropdown::close_from_outside;
use crate::live::tabs::{ProjectTabs, Tab};
use crate::parts::hue_style;
use crate::parts::icons::{icon, pin, CLOSE, PLUS};

const EDGE_PX: f64 = 12.0;
const HINT: &str = "Opens as a tab. Pin it to bring it back after a refresh.";

/// The pin and the cross of a tab, as buttons.
pub fn tab_buttons(tabs: ProjectTabs, tab: Memo<Tab>, has_titles: bool) -> impl IntoView {
    let is_pinned = move || tab.with(|tab| tab.is_pinned);
    let pin_title = move || if is_pinned() { "Pinned: comes back after a refresh. Click to unpin" } else { "Pin: bring this tab back after a refresh" };
    let close_title = move || if is_pinned() { "Close tab (a pinned tab returns after a refresh)" } else { "Close tab" };
    view! {
        <button
            type="button"
            class="px"
            aria-pressed=move || is_pinned().to_string()
            aria-label=move || format!("Pin {}", tab.get().label)
            title=move || has_titles.then(pin_title)
            on:click=move |_| tabs.toggle_pin(&tab.get_untracked().key)
        >
            {pin(is_pinned)}
        </button>
        <button type="button" class="cx" aria-label=move || format!("Close {}", tab.get().label) title=move || has_titles.then(close_title) on:click=move |_| tabs.close(&tab.get_untracked().key)>
            {icon(CLOSE)}
        </button>
    }
}

pub fn review_badge(tab: Memo<Tab>) -> impl IntoView {
    move || Some(tab.with(|tab| tab.review_count)).filter(|count| *count > 0).map(|count| view! { <b class="badge">{count}</b> })
}

/// The keys of the tabs, in their order.
pub fn keys(tabs: ProjectTabs) -> Vec<String> {
    tabs.tabs.with(|tabs| tabs.iter().map(|tab| tab.key.clone()).collect())
}

fn tab_view(tabs: ProjectTabs, key: String) -> impl IntoView {
    let (style, to, tab) = (hue_style(&key), format!("/p/{key}"), tabs.tab(key));
    let class = move || tab.with(|tab| format!("ptab{}{}", if tab.is_active { " active" } else { "" }, if tab.is_pinned { " pinned" } else { " loose" }));
    view! {
        <div class=class style=style>
            <a class="lnk" href=to aria-current=move || tab.with(|tab| tab.is_active).then_some("page")>
                <span class="dot"></span>
                <span class="nm">{move || tab.get().label}</span>
                {review_badge(tab)}
            </a>
            {tab_buttons(tabs, tab, true)}
        </div>
    }
}

/// Moves the bar so that the active tab is seen whole, beside the button that stays at its end.
fn show_active(bar: &web_sys::HtmlElement) {
    let find = |name: &str| bar.query_selector(name).ok().flatten().and_then(|found| found.dyn_into::<web_sys::HtmlElement>().ok());
    let Some(tab) = find(".ptab.active") else { return };
    let reserved = find(".padd").map_or(0.0, |button| f64::from(button.offset_width()));
    let (edges, at) = (bar.get_bounding_client_rect(), tab.get_bounding_client_rect());
    let end = edges.right() - reserved;
    let by = if at.left() < edges.left() {
        at.left() - edges.left() - EDGE_PX
    } else if at.right() > end {
        at.right() - end + EDGE_PX
    } else {
        0.0
    };
    bar.set_scroll_left(bar.scroll_left() + by as i32);
}

/// The list of all projects, under the button that opened it and never past the edge of the screen.
#[component]
fn Picker(button: NodeRef<html::Button>, #[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let tabs = expect_context::<ProjectTabs>();
    let picker = NodeRef::<html::Div>::new();
    close_from_outside(move || vec![picker.get_untracked().map(Into::into), button.get_untracked().map(Into::into)], move || on_close.run(()));
    Effect::new(move |_| {
        let (Some(picker), Some(button)) = (picker.get(), button.get()) else { return };
        let Some(around) = picker.parent_element().map(|around| around.get_bounding_client_rect()) else { return };
        let left = (button.get_bounding_client_rect().left() - around.left()).min(around.width() - f64::from(picker.offset_width()) - EDGE_PX).max(EDGE_PX);
        // A plain style value is always taken.
        let _ = web_sys::HtmlElement::style(&picker).set_property("left", &format!("{left}px"));
    });
    let choose = Callback::new(move |key: String| {
        tabs.open(&key);
        on_close.run(());
    });
    let projects = Signal::derive(move || tabs.projects());
    view! { <div class="picker" node_ref=picker role="dialog" aria-label="Open a project">{choices(projects, Some(HINT), true, choose)}</div> }
}

#[component]
pub fn TabBar() -> impl IntoView {
    let tabs = expect_context::<ProjectTabs>();
    let is_picking = RwSignal::new(false);
    let (bar, button) = (NodeRef::<html::Nav>::new(), NodeRef::<html::Button>::new());
    Effect::new(move |_| {
        tabs.tabs.track();
        if let Some(bar) = bar.get() {
            request_animation_frame(move || show_active(&bar));
        }
    });
    view! {
        <nav class="pbar" node_ref=bar aria-label="Open projects">
            <For each=move || keys(tabs) key=String::clone let:key>{tab_view(tabs, key)}</For>
            <button
                type="button"
                class=move || if is_picking.get() { "padd on" } else { "padd" }
                node_ref=button
                aria-haspopup="dialog"
                aria-expanded=move || is_picking.get().to_string()
                on:click=move |_| is_picking.update(|is_picking| *is_picking = !*is_picking)
            >
                {icon(PLUS)}
                <span>"Project"</span>
            </button>
        </nav>
        <div class="pickwrap">{move || is_picking.get().then(|| view! { <Picker button on_close=move |()| is_picking.set(false) /> })}</div>
    }
}
