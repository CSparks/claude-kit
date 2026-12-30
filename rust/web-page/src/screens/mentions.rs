//! The comments that call the reader: of one project on its page, of all of them or a chosen one from the top bar. Whether only
//! the unread ones show, and the chosen project, stand in the address.

use std::collections::HashSet;

use leptos::either::Either;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::live::changes::Changes;
use crate::live::loaded::Loaded;
use crate::live::place::Place;
use crate::live::write::Write;
use crate::parts::state::first_answer;
use crate::parts::toolbar::segmented;
use crate::rules::time::ago;
use crate::server;
use crate::server::types::{Mention, MentionProject, Mentions as Found};

const PAGE: usize = 25;
const UNREAD: &str = "unread";
static SHOWS: [(&str, &str); 2] = [("", "All"), (UNREAD, "Unread")];

/// The mentions that are being marked read, and why the last mark failed.
#[derive(Clone, Copy)]
struct Marks {
    running: RwSignal<HashSet<String>>,
    failure: RwSignal<Option<String>>,
    changes: Changes,
}

impl Marks {
    fn read(self, mention: Mention) {
        self.failure.set(None);
        self.running.update(|running| running.extend([mention.reference.clone()]));
        spawn_local(async move {
            match server::read_mention(&mention.project_key, &mention.reference).await {
                Ok(_) => self.changes.tell_mentions(),
                Err(refusal) => drop(self.failure.try_set(Some(refusal.message))),
            }
            // The reader may have left the screen meanwhile.
            let _ = self.running.try_update(|running| running.remove(&mention.reference));
        });
    }
}

fn card(marks: Marks, mention: Mention, shows_project: bool) -> impl IntoView {
    let Mention { project_key, project_name, writable, id, reference, ordinal, author, ts, excerpt, unread } = mention.clone();
    let to = format!("/p/{project_key}/t/{id}#comment-{ordinal}");
    let is_busy = Memo::new(move |_| marks.running.with(|running| running.contains(&reference)));
    let mark = move || {
        let mention = mention.clone();
        view! { <button type="button" class="btn btn-secondary mack" on:click=move |_| marks.read(mention.clone()) disabled=is_busy>{move || if is_busy.get() { "Marking…" } else { "Mark read" }}</button> }
    };
    view! {
        <article class=if unread { "mcard unread" } else { "mcard" }>
            <a class="mmain" href=to>
                <span class="mt">
                    {unread.then(|| view! { <span class="mk" role="img" aria-label="unread"></span> })}
                    {shows_project.then(|| view! { <span class="proj">{project_name}</span> })}
                    <span class="tid">{id}</span>
                    <span>{format!("@{author}")}</span>
                    <span class="age">{ago(&ts)}</span>
                </span>
                <span class="ex">{excerpt}</span>
            </a>
            {(unread && writable).then(mark)}
            {(unread && !writable).then(|| view! { <span class="muted mack" title="No local repo on this host">"read-only"</span> })}
        </article>
    }
}

/// The projects to choose from. One in the address that the server does not know stands in the list as it is.
fn project_select(place: Place, project: Memo<String>, projects: Memo<Vec<MentionProject>>) -> impl IntoView {
    let options = move || {
        let chosen = project.get();
        let option = |value: String, words: String| {
            let is_chosen = value == chosen;
            view! { <option value=value prop:selected=is_chosen>{words}</option> }
        };
        projects.with(|projects| {
            let unknown = (!chosen.is_empty() && projects.iter().all(|project| project.key != chosen)).then(|| option(chosen.clone(), chosen.clone()));
            let known = projects.iter().map(|project| option(project.key.clone(), format!("{} ({} unread of {})", project.name, project.unread, project.total))).collect_view();
            (option(String::new(), "All projects".to_string()), unknown, known)
        })
    };
    view! { <label>"Project"<select class="input" on:change=move |event| place.set_params(&[("project", &event_target_value(&event))])>{options}</select></label> }
}

fn list(marks: Marks, found: Memo<Vec<Mention>>, only_unread: Memo<bool>, shows_project: bool) -> impl IntoView {
    let limit = RwSignal::new(PAGE);
    let shown = Memo::new(move |_| found.with(|found| found.iter().filter(|mention| mention.unread || !only_unread.get()).cloned().collect::<Vec<_>>()));
    let count = Memo::new(move |_| shown.with(Vec::len));
    let more = move || {
        let left = count.get().saturating_sub(limit.get());
        (left > 0).then(|| view! { <button type="button" class="more" on:click=move |_| limit.update(|limit| *limit += PAGE)>{format!("Show {} more ({left} left)", left.min(PAGE))}</button> })
    };
    let is_empty = Memo::new(move |_| count.get() == 0);
    move || {
        if is_empty.get() {
            return Either::Left(view! { <p class="muted">{move || if only_unread.get() { "No unread mentions." } else { "No @mentions." }}</p> });
        }
        Either::Right(view! {
            <div class="mg"><For each=move || shown.get().into_iter().take(limit.get()) key=Mention::clone let:mention>{card(marks, mention, shows_project)}</For></div>
            {more}
        })
    }
}

/// `fixed` is the key of the only project to show.
#[component]
pub fn Mentions(fixed: Option<String>) -> impl IntoView {
    let (place, changes) = (expect_context::<Place>(), expect_context::<Changes>());
    let is_free = fixed.is_none();
    let project = Memo::new(move |_| fixed.clone().unwrap_or_else(|| place.param("project")));
    let show = Memo::new(move |_| place.param("show"));
    let mentions = Loaded::new(move || {
        changes.follow_mentions();
        changes.follow_focus();
        let project = project.get();
        async move { server::mentions(&project).await }
    });
    let marks = Marks { running: RwSignal::new(HashSet::new()), failure: RwSignal::new(None), changes };
    let mark_all = Write::new("could not mark read");
    let read_all = move |_| {
        let project = project.get_untracked();
        marks.failure.set(None);
        mark_all.run(async move { server::read_mentions(&project).await }, move |answer| match answer {
            Ok(_) => changes.tell_mentions(),
            Err(refusal) => marks.failure.set(Some(refusal.message)),
        });
    };
    let of = move |read: fn(&Found) -> String| move || mentions.data.with(|found| found.as_ref().map(read));
    let unread = Memo::new(move |_| mentions.data.with(|found| found.as_ref().map_or(0, |found| found.unread_count)));
    let found = Memo::new(move |_| mentions.data.with(|found| found.as_ref().map(|found| found.mentions.clone())).unwrap_or_default());
    let projects = Memo::new(move |_| mentions.data.with(|found| found.as_ref().map(|found| found.projects.clone())).unwrap_or_default());
    let only_unread = Memo::new(move |_| show.with(|show| show == UNREAD));
    let pick = Callback::new(move |show: String| place.set_params(&[("show", &show)]));
    let count = of(|found| format!("@{} · {} unread of {}", found.agent, found.unread_count, found.mentions.len()));
    first_answer(mentions, "Loading mentions…", move || {
        view! {
            <div class="ms page-col">
                <div class="toolbar mentions-filters">
                    {segmented("Show", &SHOWS, show.into(), pick)}
                    {is_free.then(|| project_select(place, project, projects))}
                    <span class="count">{count}</span>
                    <button type="button" class="btn btn-secondary" on:click=read_all disabled=move || mark_all.is_running.get() || unread.get() == 0>
                        {move || if mark_all.is_running.get() { "Marking…" } else { "Mark all read" }}
                    </button>
                </div>
                {move || marks.failure.get().map(|failure| view! { <p class="muted" role="alert">{failure}</p> })}
                {list(marks, found, only_unread, is_free)}
            </div>
        }
    })
}
