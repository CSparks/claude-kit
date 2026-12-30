//! What the maintainer asked and what was answered: of one project on its page, of all of them or a chosen one from the top
//! bar. The next page loads as the reader nears the end. The search, the status and the project stand in the address.

mod feed;
mod filters;
mod question;

use leptos::html;
use leptos::prelude::*;
use send_wrapper::SendWrapper;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{IntersectionObserver, IntersectionObserverEntry, IntersectionObserverInit};

use crate::live::place::Place;
use crate::parts::state::first_answer;
use crate::server::types::Question;
use crate::server::QuestionFilter;
use feed::Feed;
use question::question;

/// How far below the screen the end of the list is when the next page is asked for.
const NEAR_END: &str = "600px";

/// Calls `reached` when `end` comes near the screen, and at once when it is near already.
fn when_near(end: &web_sys::Element, reached: impl Fn() + 'static) {
    let told = Closure::<dyn Fn(js_sys::Array)>::new(move |seen: js_sys::Array| {
        if seen.iter().any(|entry| entry.unchecked_into::<IntersectionObserverEntry>().is_intersecting()) {
            reached();
        }
    });
    let how = IntersectionObserverInit::new();
    how.set_root_margin(NEAR_END);
    if let Ok(watch) = IntersectionObserver::new_with_options(told.as_ref().unchecked_ref(), &how) {
        watch.observe(end);
        let held = SendWrapper::new((watch, told));
        on_cleanup(move || held.0.disconnect());
    }
}

/// The names of the only project to show, when the screen is the page of one.
#[component]
pub fn Questions(fixed: Option<String>) -> impl IntoView {
    let place = expect_context::<Place>();
    let is_free = fixed.is_none();
    let filter = Memo::new(move |_| QuestionFilter { project: fixed.clone().unwrap_or_else(|| place.param("project")), status: place.param("status"), words: place.param("q") });
    let words = Memo::new(move |_| filter.get().words);
    let feed = Feed::new(filter);
    let end = NodeRef::<html::Div>::new();
    Effect::new(move |_| {
        feed.later.track();
        if let Some(end) = end.get().filter(|_| feed.has_more()) {
            when_near(&end, move || feed.load_more());
        }
    });
    let new = move || {
        let arrived = feed.arrived();
        (arrived > 0).then(|| view! { <button class="btn btn-primary questions-new" on:click=move |_| feed.first.reload()>{format!("{arrived} new, show them")}</button> })
    };
    let records = Memo::new(move |_| feed.records());
    let list = move || {
        view! {
            <div class="faqs">
                {move || records.with(Vec::is_empty).then(|| view! { <p class="muted">"No questions match."</p> })}
                <For each=move || records.get() key=Question::clone let:one>{question(one, words, is_free)}</For>
                {move || feed.has_more().then(|| view! { <div node_ref=end class="faq-end">{move || feed.is_busy.get().then_some("Loading more…")}</div> })}
            </div>
        }
    };
    view! {
        <div class="qs page-col">
            {filters::filters(place, filter, feed.first, is_free)}
            {new}
            {first_answer(feed.first, "Loading your questions…", list)}
        </div>
    }
}
