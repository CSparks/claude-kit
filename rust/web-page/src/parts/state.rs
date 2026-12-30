//! What stands in the place of an answer that is not there yet, or that failed.

use std::time::Duration;

use leptos::either::EitherOf3;
use leptos::prelude::*;

use crate::live::after;
use crate::live::loaded::Loaded;

const SLOW: Duration = Duration::from_secs(3);
const SLOW_WORDS: &str = "Still waiting for the server. It is busy reading the project stores. Trying again by itself.";

pub fn loading(label: String) -> impl IntoView {
    let is_slow = RwSignal::new(false);
    after(SLOW, move || is_slow.set(true));
    view! { <div class="async-loading" role="status">{move || if is_slow.get() { SLOW_WORDS.to_string() } else { label.clone() }}</div> }
}

/// With a `retry` it says that it goes on trying, and offers to try now.
pub fn error(message: String, retry: Option<Callback<()>>) -> impl IntoView {
    let again = retry.map(|retry| {
        view! {
            <p>"Trying again by itself every few seconds."</p>
            <button class="btn" on:click=move |_| retry.run(())>"Try now"</button>
        }
    });
    view! { <div class="async-error" role="alert"><p>{message}</p>{again}</div> }
}

/// The first answer once it is there, and until then what goes on. A newer answer never takes the screen away.
pub fn first_answer<T: Send + Sync + 'static, V: IntoView + 'static>(answer: Loaded<T>, label: &'static str, shown: impl Fn() -> V + Send + 'static) -> impl IntoView {
    let is_there = Memo::new(move |_| answer.data.with(Option::is_some));
    move || {
        if is_there.get() {
            EitherOf3::A(shown())
        } else if let Some(message) = answer.first_error() {
            EitherOf3::B(error(message, Some(Callback::new(move |()| answer.reload()))))
        } else {
            EitherOf3::C(answer.is_first().then(|| loading(label.to_string())))
        }
    }
}
