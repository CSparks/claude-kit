//! The frontmatter of every ticket file of a folder, read once per change (scripts/ticket-heads.mjs).

use std::fs;

use kit_base::stat_cache::{path_key, stat_cached, stat_markdown_files};
use serde_json::Value;

use crate::js::pattern;
use crate::tickets::frontmatter::{field, list_field, split_frontmatter};

const SKIP: &[&str] = &["_TEMPLATE.md", "INDEX.md"];

pub struct Head {
    pub path: String,
    pub name: String,
    /// None for a file with no frontmatter.
    pub fm: Option<String>,
}

impl Head {
    /// The id the block gives, else the one the file name holds; None without either.
    pub fn id(&self, fm: &str) -> Option<String> {
        let given = Some(field(fm, "id")).filter(|id| !id.is_empty());
        given.or_else(|| pattern!(r"[A-Za-z]+-\d+").find(&self.name).map(|found| found.as_str().to_string()))
    }
}

/// In folder order; empty without the folder.
pub fn heads(cache: &str, folder: &str) -> Vec<Head> {
    let files = stat_markdown_files(folder, |name| SKIP.contains(&name));
    let block = |path: &str| {
        let text = fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
        split_frontmatter(&text).map_or(Value::Null, |parts| Value::from(parts.fm))
    };
    let blocks = stat_cached(cache, &format!("ticket-blocks-{}", path_key(folder)), &files, block);
    files.into_iter().zip(blocks).map(|(file, fm)| Head { path: file.path, name: file.name, fm: fm.as_str().map(str::to_string) }).collect()
}

/// One row of the board.
#[derive(Clone, Debug, Default)]
pub struct Ticket {
    pub id: String,
    pub archived: bool,
    pub title: String,
    pub kind: String,
    pub status: String,
    pub priority: String,
    pub milestone: String,
    pub aka: Vec<String>,
    pub parent: String,
    pub regressed_from: String,
    pub causing_commit: String,
    pub fixed_commit: String,
    pub supersedes: String,
    pub superseded_by: String,
    pub introduced_by: String,
    pub produced_by: String,
    pub informs: Vec<String>,
}

fn or(text: String, other: &str) -> String {
    if text.is_empty() { other.to_string() } else { text }
}

pub fn tickets(cache: &str, folder: &str, archived: bool) -> Vec<Ticket> {
    heads(cache, folder)
        .into_iter()
        .map(|head| {
            let fm = head.fm.as_deref().unwrap_or_default();
            let id = head.id(fm).unwrap_or_else(|| head.name.trim_end_matches(".md").to_string());
            let text = |key: &str| field(fm, key);
            Ticket {
                archived,
                title: or(text("title"), &id),
                kind: or(text("type"), "—"),
                status: or(text("status"), "—"),
                priority: or(text("priority"), "—"),
                milestone: text("milestone"),
                aka: list_field(fm, "aka"),
                parent: text("parent"),
                regressed_from: or(text("regressed_from"), &text("regression_of")),
                causing_commit: text("causing_commit"),
                fixed_commit: text("fixed_commit"),
                supersedes: text("supersedes"),
                superseded_by: text("superseded_by"),
                introduced_by: text("introduced_by"),
                produced_by: text("produced_by"),
                informs: list_field(fm, "informs"),
                id,
            }
        })
        .collect()
}
