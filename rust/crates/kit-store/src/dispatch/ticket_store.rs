//! Which checkout's store holds a ticket, and whether an agent owns it (hooks/lib/ticket-store.mjs).

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use regex::Regex;
use serde_json::Value;

use super::{string_or_empty, Row};
use crate::frameworks::cap_routing::Project;
use crate::tickets::frontmatter::{field, frontmatter_block};

/// `ticketNotes(root, ticket)` of scripts/broker/red-run.mjs, which lives above this crate.
pub type TicketNotes<'a> = &'a dyn Fn(&str, &str) -> Option<String>;

const META_DIRS: [&[&str]; 3] = [&["tickets"], &["tickets", "archive"], &["requests"]];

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

fn meta_in(repo: &str, ticket: &str) -> Option<TicketMeta> {
    let prefix = format!("{ticket}-");
    META_DIRS.iter().find_map(|parts| {
        let mut all = vec![repo, ".ai"];
        all.extend_from_slice(parts);
        let dir = jspath::join(Style::native(), &all);
        let mut names: Vec<String> = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let file = names.iter().find(|n| n.starts_with(&prefix) && n.ends_with(".md"))?;
        let text = String::from_utf8_lossy(&std::fs::read(jspath::join(Style::native(), &[&dir, file])).ok()?).into_owned();
        let meta = frontmatter_block(&text);
        let kind = Some(field(meta, "type")).filter(|k| !k.is_empty());
        let fallback = if parts[0] == "requests" { "request" } else { "" };
        Some(TicketMeta { kind: kind.unwrap_or_else(|| fallback.to_string()), status: field(meta, "status"), title: field(meta, "title") })
    })
}

/// Read from the ticket file (tickets, archive, requests); None when no store holds it.
pub fn ticket_meta(root: &str, ticket: &str, table: &[Project]) -> Option<TicketMeta> {
    meta_in(root, ticket).or_else(|| project_repo(ticket, table).and_then(|repo| meta_in(&repo, ticket)))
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
