//! What happened to a ticket, oldest first, in a box that opens at its end. A comment that calls the reader and was not read
//! says so.

use leptos::either::Either;
use leptos::html;
use leptos::prelude::*;

use crate::parts::markdown::markdown;
use crate::rules::activity::Entry;
use crate::rules::notes::with_names_marked;
use crate::rules::time::friendly;
use crate::server::types::{Comment, Event};

/// A time to read; the exact stamp of the store shows on hover.
fn time(stamp: &str) -> impl IntoView {
    view! { <time class="activity-time" title=stamp.to_string()>{friendly(stamp)}</time> }
}

fn comment(comment: Comment) -> impl IntoView {
    let class = if comment.unread { "activity-item activity-comment unread" } else { "activity-item activity-comment" };
    view! {
        <div id=format!("comment-{}", comment.ordinal) class=class>
            <div class="activity-head">
                <span class="activity-kind">"comment"</span>
                <span class="activity-author">{comment.author}</span>
                {comment.unread.then(|| view! { <span class="unread-badge">"unread @mention"</span> })}
                {time(&comment.ts)}
            </div>
            {markdown(&with_names_marked(&comment.text), "activity-body")}
        </div>
    }
}

fn event(event: Event) -> impl IntoView {
    let class = format!("activity-item activity-history event-{}", event.event);
    view! {
        <div class=class>
            <div class="activity-head"><span class="activity-kind">{event.event}</span>{time(&event.ts)}</div>
            {(!event.detail.is_empty()).then(|| markdown(&event.detail, "activity-body"))}
        </div>
    }
}

pub fn activity(entries: Vec<Entry>) -> impl IntoView {
    if entries.is_empty() {
        return Either::Left(view! { <p class="muted">"No activity yet."</p> });
    }
    let frame = NodeRef::<html::Div>::new();
    Effect::new(move |_| {
        if let Some(frame) = frame.get() {
            request_animation_frame(move || frame.set_scroll_top(frame.scroll_height()));
        }
    });
    let row = |entry| match entry {
        Entry::Comment(said) => Either::Left(comment(said)),
        Entry::Event(happened) => Either::Right(event(happened)),
    };
    Either::Right(view! {
        <div class="activity-scroll" node_ref=frame tabindex="0" aria-label="Activity, newest at the bottom">
            <div class="activity-stream">{entries.into_iter().map(row).collect_view()}</div>
        </div>
    })
}
