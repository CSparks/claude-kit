//! What the server answers, as far as the page shows it.

use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct Me {
    pub alias: String,
}

#[derive(Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub key: String,
    pub name: String,
    pub display_name: String,
    pub open_count: usize,
    pub review_count: usize,
    pub last_activity: Option<String>,
    pub types: Vec<String>,
    /// Highest first.
    pub priorities: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticket {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub status: String,
    pub priority: String,
    pub title: String,
    /// Only on a ticket that was asked for by the hours since it closed.
    pub closed_at: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct Criterion {
    /// What a tick addresses, whatever row it is drawn in.
    pub index: usize,
    pub text: String,
    pub checked: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct TicketLink {
    pub rel: String,
    pub to: String,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Event {
    pub ts: String,
    pub event: String,
    pub detail: String,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Comment {
    pub ordinal: usize,
    pub ts: String,
    pub author: String,
    pub text: String,
    pub unread: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TicketDetail {
    #[serde(rename = "type")]
    pub kind: String,
    pub status: String,
    pub priority: String,
    pub title: String,
    pub milestone: Option<String>,
    /// The web address of the repository.
    pub remote_url: Option<String>,
    pub links: Vec<TicketLink>,
    pub description: String,
    pub acceptance_criteria: Vec<Criterion>,
    pub notes: String,
    pub history: Vec<Event>,
    pub comments: Vec<Comment>,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct WaitingItem {
    /// `review`, `question` or `needs`.
    pub kind: String,
    pub id: Option<String>,
    pub title: Option<String>,
    pub text: String,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct WaitingGroup {
    pub project: String,
    pub label: String,
    pub items: Vec<WaitingItem>,
}

#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mention {
    pub project_key: String,
    pub project_name: String,
    pub writable: bool,
    pub id: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub ordinal: usize,
    pub author: String,
    pub ts: String,
    pub excerpt: String,
    pub unread: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct MentionProject {
    pub key: String,
    pub name: String,
    pub total: usize,
    pub unread: usize,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mentions {
    pub agent: String,
    pub unread_count: usize,
    pub mentions: Vec<Mention>,
    pub projects: Vec<MentionProject>,
}

#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct Answer {
    pub at: String,
    pub text: String,
}

#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct Dismissal {
    pub reason: String,
}

#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    pub asked: String,
    pub project_name: String,
    pub words: String,
    pub message: String,
    pub status: String,
    pub answers: Vec<Answer>,
    pub dismissed: Option<Dismissal>,
    pub unseen: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Counts {
    pub open: usize,
    pub answered: usize,
    pub dismissed: usize,
    pub total: usize,
    pub unseen: usize,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct QuestionProject {
    pub name: String,
    pub label: String,
    pub total: usize,
    pub open: usize,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Questions {
    pub records: Vec<Question>,
    pub pages: usize,
    pub counts: Counts,
    pub projects: Vec<QuestionProject>,
}

#[derive(Clone, Deserialize)]
pub struct Created {
    pub id: String,
}
