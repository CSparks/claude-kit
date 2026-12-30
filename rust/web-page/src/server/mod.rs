//! Everything the page asks of the server it came from.

pub mod request;
pub mod types;

use std::cell::RefCell;

use futures::future::{FutureExt, LocalBoxFuture, Shared};
use serde_json::{json, Value};

use request::{send, with_query, Refusal};
use types::{Created, Me, Mentions, Project, Questions, Ticket, TicketDetail, WaitingGroup};

type Asked<T> = Result<T, Refusal>;
type SharedProjects = Shared<LocalBoxFuture<'static, Asked<Vec<Project>>>>;

/// How long the parts of the page share one answer for the list of projects.
const PROJECTS_SHARE_MS: f64 = 4000.0;

thread_local! {
    static PROJECTS: RefCell<Option<(f64, SharedProjects)>> = const { RefCell::new(None) };
}

pub async fn me() -> Asked<Me> {
    send("GET", "/me", None).await
}

pub async fn projects() -> Asked<Vec<Project>> {
    let now = js_sys::Date::now();
    let held = PROJECTS.with_borrow(|held| held.as_ref().filter(|(at, _)| now - at < PROJECTS_SHARE_MS).map(|(_, asked)| asked.clone()));
    let asked = held.unwrap_or_else(|| {
        let asked = async { send("GET", "/projects", None).await }.boxed_local().shared();
        PROJECTS.set(Some((now, asked.clone())));
        asked
    });
    let answer = asked.await;
    if answer.is_err() {
        forget_projects();
    }
    answer
}

/// The next to ask gets a new answer.
pub fn forget_projects() {
    PROJECTS.set(None);
}

pub async fn waiting() -> Asked<Vec<WaitingGroup>> {
    send("GET", "/waiting", None).await
}

/// The open tickets, and with a number of hours those closed in them.
pub async fn tickets(key: &str, closed_within_hours: Option<u32>) -> Asked<Vec<Ticket>> {
    let hours = closed_within_hours.map(|hours| hours.to_string()).unwrap_or_default();
    send("GET", &with_query(&format!("/projects/{key}/tickets"), &[("closedWithinHours", &hours)]), None).await
}

pub async fn ticket(key: &str, id: &str, agent: &str) -> Asked<TicketDetail> {
    send("GET", &with_query(&format!("/projects/{key}/tickets/{id}"), &[("agent", agent)]), None).await
}

/// Those of every project when `project` is empty.
pub async fn mentions(project: &str) -> Asked<Mentions> {
    send("GET", &with_query("/mentions", &[("project", project)]), None).await
}

#[derive(Clone, PartialEq, Default)]
pub struct QuestionFilter {
    pub project: String,
    pub status: String,
    pub words: String,
}

pub async fn questions(filter: &QuestionFilter, page: usize, page_size: usize) -> Asked<Questions> {
    let values = [("project", filter.project.as_str()), ("status", &filter.status), ("q", &filter.words), ("page", &page.to_string()), ("pageSize", &page_size.to_string())];
    send("GET", &with_query("/questions", &values), None).await
}

/// Notes that every answer up to `up_to` was seen.
pub async fn see_questions(up_to: &str) -> Asked<Value> {
    send("POST", "/questions/seen", Some(json!({ "upTo": up_to }))).await
}

pub async fn comment(key: &str, id: &str, text: &str, author: &str) -> Asked<Value> {
    send("POST", &format!("/projects/{key}/tickets/{id}/comments"), Some(json!({ "text": text, "author": author }))).await
}

/// Moves a ticket; a move back needs its `reason`.
pub async fn move_ticket(key: &str, id: &str, to: &str, agent: &str, reason: Option<&str>) -> Asked<Value> {
    let mut body = json!({ "status": to, "agent": agent });
    if let Some(reason) = reason {
        body["comment"] = json!({ "text": reason });
    }
    send("POST", &format!("/projects/{key}/tickets/{id}/status"), Some(body)).await
}

pub async fn set_criterion(key: &str, id: &str, index: usize, is_checked: bool) -> Asked<Value> {
    let act = if is_checked { "tick" } else { "untick" };
    send("POST", &format!("/projects/{key}/tickets/{id}/criteria/{index}/{act}"), Some(json!({}))).await
}

pub async fn add_criterion(key: &str, id: &str, text: &str) -> Asked<Value> {
    send("POST", &format!("/projects/{key}/tickets/{id}/criteria"), Some(json!({ "text": text }))).await
}

pub struct Draft {
    pub kind: String,
    pub title: String,
    pub priority: String,
    pub description: String,
}

pub async fn new_ticket(key: &str, draft: &Draft) -> Asked<Created> {
    let mut body = json!({ "type": draft.kind, "title": draft.title, "priority": draft.priority });
    if !draft.description.is_empty() {
        body["description"] = draft.description.as_str().into();
    }
    send("POST", &format!("/projects/{key}/tickets"), Some(body)).await
}

pub async fn rename_project(key: &str, name: &str) -> Asked<Value> {
    send("PATCH", &format!("/projects/{key}"), Some(json!({ "displayName": name }))).await
}

pub async fn read_mention(project: &str, reference: &str) -> Asked<Value> {
    send("POST", "/mentions/ack", Some(json!({ "projectKey": project, "ref": reference }))).await
}

/// Those of every project when `project` is empty.
pub async fn read_mentions(project: &str) -> Asked<Value> {
    let body = if project.is_empty() { json!({}) } else { json!({ "project": project }) };
    send("POST", "/mentions/ack-all", Some(body)).await
}
