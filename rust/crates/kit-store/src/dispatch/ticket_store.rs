//! Which checkout's store holds a ticket, and whether an agent owns it (hooks/lib/ticket-store.mjs).

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use regex::Regex;
use serde_json::Value;

use super::{string_or_empty, Row};
use crate::cache::{project_items, Query};
use crate::frameworks::cap_routing::Project;

/// `ticketNotes(root, ticket)` of scripts/broker/red-run.mjs, which lives above this crate.
pub type TicketNotes<'a> = &'a dyn Fn(&str, &str) -> Option<String>;

#[derive(Clone, Debug, PartialEq)]
pub struct TicketMeta {
    pub kind: String,
    pub status: String,
    pub title: String,
}

static KEY_OF_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([A-Z0-9]+)-T[0-9]+$").expect("fixed pattern"));

fn canonical(path: &str) -> String {
    let abs = jspath::resolve(Style::native(), "", &[path]);
    jspath::realpath(&abs).unwrap_or(abs).replace('\\', "/").to_lowercase()
}

fn project_repo(ticket: &str, table: &[Project]) -> Option<String> {
    let key = KEY_OF_ID.captures(ticket)?.get(1)?.as_str();
    let project = table.iter().find(|p| !p.key.is_empty() && p.key.to_uppercase() == key)?;
    Some(jspath::dirname(Style::native(), &project.ai_dir))
}

/// The checkout whose `.ai/tickets` holds `ticket`: `root` first, then the project whose id key prefixes it.
pub fn ticket_store(root: &str, ticket: &str, table: &[Project], notes: TicketNotes) -> Option<String> {
    if notes(root, ticket).is_some() {
        return Some(root.to_string());
    }
    project_repo(ticket, table).filter(|repo| notes(repo, ticket).is_some())
}

fn meta_in(env: &Env, repo: &str, ticket: &str) -> Option<TicketMeta> {
    let query = Query { stores: &["tickets", "requests"], ids: &[ticket], ..Query::default() };
    let found = project_items(env, repo, query).ok()?;
    // A live ticket before an archived one before a request.
    let rank = |file: &str| (file.starts_with("requests/"), file.matches('/').count());
    let (item, _) = found.into_iter().min_by_key(|(item, _)| rank(&item.file))?;
    // The hydrate writes the store's id letter for a file that names no type.
    let kind = match (item.store.as_str(), item.kind.as_str()) {
        ("requests", "" | "R") => "request".to_string(),
        ("tickets", "T") => String::new(),
        _ => item.kind,
    };
    Some(TicketMeta { kind, status: item.status, title: item.title })
}

/// What the database holds of a ticket or request; None when no store has it or the database does not answer.
pub fn ticket_meta(env: &Env, root: &str, ticket: &str, table: &[Project]) -> Option<TicketMeta> {
    meta_in(env, root, ticket).or_else(|| project_repo(ticket, table).and_then(|repo| meta_in(env, &repo, ticket)))
}

/// The tickets of `tickets` that the row cited and that live in the checkout it works in.
pub fn owned_tickets(root: &str, row: &Row, tickets: &[String], table: &[Project], notes: TicketNotes) -> Vec<String> {
    let wanted: HashSet<&str> = tickets.iter().map(String::as_str).collect();
    let tree = Some(string_or_empty(row.get("targetRoot"))).filter(|t| !t.is_empty()).unwrap_or_else(|| root.to_string());
    let cited = row.get("tickets").and_then(Value::as_array);
    cited
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|t| wanted.contains(t))
        .filter(|t| ticket_store(root, t, table, notes).is_some_and(|store| canonical(&tree) == canonical(&store)))
        .map(str::to_string)
        .collect()
}
