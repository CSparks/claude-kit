//! Buttons of which one is marked.

use leptos::prelude::*;

/// Each option is a value and its name. A value outside of them marks none.
pub fn segmented(label: &'static str, options: &'static [(&'static str, &'static str)], value: Signal<String>, pick: Callback<String>) -> impl IntoView {
    let button = move |(option, name): &'static (&'static str, &'static str)| {
        let is_on = move || value.with(|value| value == option);
        view! {
            <button type="button" class=move || is_on().then_some("on") aria-pressed=move || is_on().to_string() on:click=move |_| pick.run(option.to_string())>{*name}</button>
        }
    };
    view! { <div class="seg" role="group" aria-label=label>{options.iter().map(button).collect_view()}</div> }
}
