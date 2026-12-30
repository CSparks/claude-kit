//! The first page of a project: how its tickets stand, over five panels with what waits, what is new and what comes next. On a
//! narrow screen the styles hide the rows past the first few of a panel.

use leptos::prelude::*;

use crate::live::changes::Changes;
use crate::live::loaded::Loaded;
use crate::parts::state::first_answer;
use crate::rules::lanes::{by_priority, marker, DOING, REVIEW, TODO};
use crate::rules::time::ago;
use crate::server::request::encoded;
use crate::server::types::{Mention, Project, Question, Ticket};
use crate::server::{self, QuestionFilter};

const LEAD_ROWS: usize = 8;
const ROWS: usize = 4;
const QUESTIONS_ASKED: usize = 100;

#[derive(Clone)]
struct Records {
    tickets: Vec<Ticket>,
    questions: Vec<Question>,
    mentions: Vec<Mention>,
}

fn row_class(is_over: bool, is_unread: bool) -> String {
    format!("row{}{}", if is_unread { " unread" } else { "" }, if is_over { " over" } else { "" })
}

fn ticket_row(key: &str, ticket: Ticket, is_lead: bool, is_over: bool) -> impl IntoView {
    let marker = marker(&ticket.priority).map(str::to_string);
    let class = marker.as_ref().map_or_else(|| "pri".to_string(), |marker| format!("pri {marker}"));
    let to = format!("/p/{key}/t/{}", ticket.id);
    view! {
        <a class=row_class(is_over, false) href=to>
            {is_lead.then(|| view! { <span class=class title=marker></span> })}
            <span class="tid">{ticket.id}</span>
            <span class="tt">{ticket.title}</span>
        </a>
    }
}

fn dot(is_new: bool) -> impl IntoView {
    view! { <span class=if is_new { "mk new" } else { "mk" }></span> }
}

fn question_row(key: &str, question: Question, is_over: bool) -> impl IntoView {
    view! {
        <a class=row_class(is_over, question.unseen) href=format!("/p/{key}/questions?sel={}", encoded(&question.id))>
            {dot(question.unseen)}
            <span class="tt">{question.words}</span>
            <span class="age">{ago(&question.asked)}</span>
        </a>
    }
}

fn mention_row(key: &str, mention: Mention, is_over: bool) -> impl IntoView {
    view! {
        <a class=row_class(is_over, mention.unread) href=format!("/p/{key}/t/{}#comment-{}", mention.id, mention.ordinal)>
            {dot(mention.unread)}
            <span class="tid">{format!("@{}", mention.author)}</span>
            <span class="tt">{mention.excerpt}</span>
            <span class="age">{ago(&mention.ts)}</span>
        </a>
    }
}

/// A panel of rows; past `cap` of them a link at its end opens the whole list at `to`. `row` gets an item and whether it is past.
fn panel<T, V: IntoView + 'static>((area, title): (&'static str, &'static str), items: Vec<T>, cap: usize, (to, noun): (String, &str), row: impl Fn(T, bool) -> V) -> AnyView {
    let count = items.len();
    let rest = (count > cap).then(|| view! { <a class="rest" href=to>{format!("See all {count} {noun}")}</a> });
    view! {
        <section class=format!("panel {area}")>
            <div class="ph"><h2>{title}</h2><span class="n">{count}</span></div>
            <div class="list">
                {items.into_iter().enumerate().map(|(at, item)| row(item, at >= cap)).collect_view()}
                {(count == 0).then(|| view! { <div class="empty">"Nothing here"</div> })}
            </div>
            {rest}
        </section>
    }
    .into_any()
}

fn whole(project: &Project, records: Records) -> impl IntoView {
    let Records { tickets, questions, mentions } = records;
    let (key, base) = (project.key.as_str(), format!("/p/{}", project.key));
    let lane = |status: &str| by_priority(tickets.iter().filter(|ticket| ticket.status == status).cloned().collect(), &project.priorities);
    let (waiting, doing, next) = (lane(REVIEW), lane(DOING), lane(TODO));
    let share = |count: usize| format!("flex: {count} 1 0%;");
    let kanban = |lane: &str| (format!("{base}/kanban?lane={lane}"), "in Kanban");
    let questions = questions.into_iter().filter(|question| question.status == "open" || question.unseen).collect();
    let mentions = mentions.into_iter().filter(|mention| mention.unread).collect();
    let of_lane = |is_lead: bool| move |ticket, is_over| ticket_row(key, ticket, is_lead, is_over);
    view! {
        <div class="ov page-col">
            <div class="band">
                <span class="open"><b>{waiting.len() + doing.len() + next.len()}</b>" open"</span>
                <div class="pipe" aria-hidden="true">
                    <i class="s-doing" style=share(doing.len())></i>
                    <i class="s-review" style=share(waiting.len())></i>
                    <i class="s-todo" style=share(next.len())></i>
                </div>
                <span class="legend">{format!("{} in progress · {} to do", doing.len(), next.len())}</span>
            </div>
            <div class="cols">
                {panel(("a-wait", "Waiting on you"), waiting, LEAD_ROWS, kanban(REVIEW), of_lane(true))}
                {panel(("a-ques", "Questions"), questions, ROWS, (format!("{base}/questions"), "questions"), |question, is_over| question_row(key, question, is_over))}
                {panel(("a-ment", "Mentions"), mentions, ROWS, (format!("{base}/mentions"), "mentions"), |mention, is_over| mention_row(key, mention, is_over))}
                {panel(("a-doing", "In progress"), doing, ROWS, kanban(DOING), of_lane(false))}
                {panel(("a-next", "Up next"), next, ROWS, kanban(TODO), of_lane(false))}
            </div>
        </div>
    }
}

#[component]
pub fn Overview(project: Memo<Project>) -> impl IntoView {
    let changes = expect_context::<Changes>();
    let records = Loaded::new(move || {
        changes.follow_focus();
        changes.follow_projects();
        let Project { key, name, .. } = project.get_untracked();
        async move {
            let filter = QuestionFilter { project: name, ..QuestionFilter::default() };
            let asked = (server::tickets(&key, None), server::questions(&filter, 1, QUESTIONS_ASKED), server::mentions(&key));
            let (tickets, questions, mentions) = futures::try_join!(asked.0, asked.1, asked.2)?;
            Ok(Records { tickets, questions: questions.records, mentions: mentions.mentions })
        }
    });
    let shown = move || records.data.get().map(|records| whole(&project.get(), records));
    first_answer(records, "Loading the overview…", move || shown)
}
