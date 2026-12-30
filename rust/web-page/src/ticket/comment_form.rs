//! The box for a new comment, under the name of the reader unless they type another.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use super::Target;
use crate::live::viewer::Viewer;
use crate::live::write::Write;
use crate::parts::refused;
use crate::server;

const ROWS: &str = "3";

pub fn comment_form(target: Target) -> impl IntoView {
    let viewer = expect_context::<Viewer>();
    let typed_author = RwSignal::new(None::<String>);
    let author = move || typed_author.get().unwrap_or_else(|| viewer.name());
    let (text, write) = (RwSignal::new(String::new()), Write::new("failed to post comment"));
    let is_empty = move || text.with(|text| text.trim().is_empty());
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        let (said, author) = (text.get_untracked().trim().to_string(), untrack(author).trim().to_string());
        if said.is_empty() || author.is_empty() {
            return;
        }
        let ask = async move { server::comment(&target.key(), &target.id(), &said, &author).await };
        write.run(ask, move |answer| {
            if answer.is_ok() {
                text.set(String::new());
                target.reload();
            }
        });
    };
    view! {
        <form class="comment-form" on:submit=submit>
            <div class="comment-form-row">
                <label>
                    <span>"Author"</span>
                    <input class="input author-input" prop:value=author on:input=move |event| typed_author.set(Some(event_target_value(&event))) />
                </label>
            </div>
            <textarea class="input comment-textarea" placeholder="Add a comment… use @handle to mention" rows=ROWS prop:value=text on:input=move |event| text.set(event_target_value(&event))></textarea>
            {refused(write)}
            <div class="comment-form-actions">
                <button type="submit" class="btn btn-primary" disabled=move || write.is_running.get() || is_empty()>
                    {move || if write.is_running.get() { "Posting…" } else { "Comment" }}
                </button>
            </div>
        </form>
    }
}
