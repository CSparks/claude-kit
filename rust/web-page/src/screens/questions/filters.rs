//! What the questions are cut to. The words of the search reach the address after a short pause in the typing.

use std::time::Duration;

use leptos::prelude::*;

use crate::live::after;
use crate::live::loaded::Loaded;
use crate::live::place::Place;
use crate::parts::focused;
use crate::parts::toolbar::segmented;
use crate::server::types::Questions;
use crate::server::QuestionFilter;

const PAUSE: Duration = Duration::from_millis(250);
static STATUSES: [(&str, &str); 4] = [("", "All"), ("open", "Open"), ("unseen", "New answers"), ("answered", "Answered")];

/// The projects to choose from. One in the address that the server does not know stands in the list as it is.
fn project_select(place: Place, filter: Memo<QuestionFilter>, found: Loaded<Questions>) -> impl IntoView {
    let projects = Memo::new(move |_| found.data.with(|found| found.as_ref().map(|found| found.projects.clone())).unwrap_or_default());
    let options = move || {
        let chosen = filter.get().project;
        let option = |value: String, words: String| {
            let is_chosen = value == chosen;
            view! { <option value=value prop:selected=is_chosen>{words}</option> }
        };
        projects.with(|projects| {
            let unknown = (!chosen.is_empty() && projects.iter().all(|project| project.name != chosen)).then(|| option(chosen.clone(), chosen.clone()));
            let known = projects.iter().map(|project| option(project.name.clone(), format!("{} ({} open of {})", project.label, project.open, project.total))).collect_view();
            (option(String::new(), "All projects".to_string()), unknown, known)
        })
    };
    view! { <label>"Project"<select class="input" on:change=move |event| place.set_params(&[("project", &event_target_value(&event)), ("page", "")])>{options}</select></label> }
}

pub fn filters(place: Place, filter: Memo<QuestionFilter>, found: Loaded<Questions>, is_free: bool) -> impl IntoView {
    let words = Memo::new(move |_| filter.get().words);
    let typed = RwSignal::new(words.get_untracked());
    Effect::new(move |_| {
        let typed = typed.get();
        if typed != words.get() {
            after(PAUSE, move || place.set_params(&[("q", &typed), ("page", "")]));
        }
    });
    let status = Signal::derive(move || filter.get().status);
    let pick = Callback::new(move |status: String| place.set_params(&[("status", &status), ("page", "")]));
    view! {
        <div class="toolbar questions-filters">
            <label>
                "Search"
                <input class="input" type="search" placeholder="words in a question or an answer" node_ref=focused() prop:value=typed on:input=move |event| typed.set(event_target_value(&event)) />
            </label>
            {segmented("Status", &STATUSES, status, pick)}
            {is_free.then(|| project_select(place, filter, found))}
        </div>
    }
}
