//! One store file as the database's rows (scripts/db-parse.mjs, scripts/item-front.mjs). No database here.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use kit_base::{jspath, jstext};
use serde_json::{Map, Value};

use crate::js::pattern;
use crate::tickets::frontmatter::{field, frontmatter_block, list_field};
use crate::tickets::id_utils::{StoreFile, STORE_TYPE};

/// The items table holds these two, so the frontmatter row leaves them out.
const IN_ITEMS: &[&str] = &["title", "summary"];
const MINUTE_UNITS: usize = 16;
/// Where the search for the closing fence begins: past the opening dashes.
const FENCE_UNITS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub ts: String,
    pub event: String,
    pub detail: String,
}

/// What the database keeps of one file. Text a file does not give is "".
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub scope: String,
    pub store: String,
    pub kind: String,
    pub status: String,
    pub priority: String,
    pub title: String,
    pub summary: String,
    pub parent: String,
    pub milestone: String,
    pub num: Option<i64>,
    pub archived: bool,
    /// Relative to the `.ai` folder, with `/`.
    pub file: String,
    pub aka: Vec<String>,
    /// `(relation, target)` in the order they are written.
    pub links: Vec<(&'static str, String)>,
    pub produced_by: String,
    pub informs: Vec<String>,
    pub history: Vec<Event>,
    pub body: String,
    /// Every other frontmatter key with its value, as JSON.
    pub front: String,
}

fn utf16_prefix(text: &str, units: usize) -> &str {
    let mut taken = 0;
    for (at, c) in text.char_indices() {
        taken += c.len_utf16();
        if taken > units {
            return &text[..at];
        }
    }
    text
}

/// The text after the closing fence; the whole text when the block is missing or empty.
pub fn body_of<'a>(text: &'a str, block: &str) -> &'a str {
    if block.is_empty() {
        return text;
    }
    let from = text.char_indices().nth(FENCE_UNITS).map_or(text.len(), |(at, _)| at);
    let fence = "\n---";
    text[from..].find(fence).map_or(text, |at| &text[from + at + fence.len()..])
}

/// Dated bullets anywhere in the body: `- [2026-01-31 10:20] (event) detail`.
fn history_events(body: &str) -> Vec<Event> {
    let bullet = pattern!(
        r"(?:(?m:^)|[\r\x{2028}\x{2029}])[-*]\s*\[(\d{4}-\d{2}-\d{2}(?:[ Tt]\d{2}:\d{2})?)\]\s*(?:\(([A-Za-z]+)\)\s*)?([^\n\r\x{2028}\x{2029}]*)"
    );
    bullet
        .captures_iter(body)
        .map(|found| Event {
            ts: found[1].replacen(' ', "T", 1),
            event: found.get(2).map_or("note", |event| event.as_str()).to_string(),
            detail: jstext::trim(&found[3]).to_string(),
        })
        .collect()
}

/// An item without a created event gets one from its frontmatter date.
fn with_created(mut events: Vec<Event>, block: &str, title: &str) -> Vec<Event> {
    if events.iter().any(|event| event.event == "created") {
        return events;
    }
    let given = Some(field(block, "created")).filter(|at| !at.is_empty()).unwrap_or_else(|| field(block, "date"));
    let ts = utf16_prefix(&given, MINUTE_UNITS).replacen(' ', "T", 1);
    if pattern!(r"^\d{4}-\d{2}-\d{2}").is_match(&ts) {
        events.insert(0, Event { ts, event: "created".to_string(), detail: title.to_string() });
    }
    events
}

/// The word of a leading `(type)` on the body.
fn leading_type(body: &str) -> &str {
    let start = body.trim_start_matches(jstext::is_space);
    pattern!(r"^\(([A-Za-z][\w-]*)\)").captures(start).and_then(|found| found.get(1)).map_or("", |word| word.as_str())
}

fn front_fields(block: &str) -> String {
    let mut fields = Map::new();
    for found in pattern!(r"(?m)^([A-Za-z_][\w-]*):").captures_iter(block) {
        let key = &found[1];
        if !IN_ITEMS.contains(&key) && !fields.contains_key(key) {
            fields.insert(key.to_string(), Value::String(field(block, key)));
        }
    }
    jstext::to_json(&Value::Object(fields))
}

fn first_of(texts: [String; 2]) -> String {
    let [first, second] = texts;
    if first.is_empty() { second } else { first }
}

/// The links of the block and the `[[ID]]` mentions of the body, each once, then the named relations.
fn links_of(block: &str, body: &str, parent: &str) -> Vec<(&'static str, String)> {
    let mentions = pattern!(r"\[\[([A-Za-z]+-[A-Za-z]?\d+)\]\]").captures_iter(body).map(|found| found[1].to_string());
    let mut known = HashSet::new();
    let mut links: Vec<(&'static str, String)> = Vec::new();
    for to in list_field(block, "links").into_iter().chain(mentions) {
        if known.insert(to.clone()) {
            links.push(("link", to));
        }
    }
    let named = [
        ("parent", parent.to_string()),
        ("regressed_from", first_of([field(block, "regressed_from"), field(block, "regression_of")])),
        ("introduced_by", field(block, "introduced_by")),
        ("caused_by", field(block, "causing_commit")),
        ("fixed_by", field(block, "fixed_commit")),
        ("supersedes", field(block, "supersedes")),
        ("superseded_by", field(block, "superseded_by")),
        ("amends", field(block, "amends")),
    ];
    links.extend(named.into_iter().filter(|(_, to)| !to.is_empty()));
    links
}

/// The stable id of a file that names none.
fn synthetic_id(scope: &str, store: &str, file: &str) -> String {
    let stem = file.strip_suffix(".md").unwrap_or(file);
    format!("{}-{}-{stem}", if scope.is_empty() { "X" } else { scope }, store.to_uppercase())
}

/// The row of a file's text. `key` is the id key of the project whose store holds the file: the row is that project's,
/// whatever key its id carries.
pub fn row_of(text: &str, entry: &StoreFile, key: &str) -> Row {
    let block = frontmatter_block(text);
    let body = body_of(text, block);
    // An id only the file name gives is not taken: the JavaScript writes such a file under its synthetic id too.
    let id = Some(field(block, "id")).filter(|id| !id.is_empty()).unwrap_or_else(|| synthetic_id(key, &entry.store, &entry.file));
    let letter = STORE_TYPE.iter().find(|(name, _)| *name == entry.store).map_or(entry.store.as_str(), |(_, letter)| letter);
    let kind = [field(block, "type"), leading_type(body).to_string()].into_iter().find(|kind| !kind.is_empty());
    let (title, parent) = (field(block, "title"), field(block, "parent"));
    Row {
        num: pattern!(r"(\d+)$").captures(&id).and_then(|found| found[1].parse().ok()),
        scope: key.to_string(),
        store: entry.store.clone(),
        kind: kind.unwrap_or_else(|| letter.to_string()),
        status: field(block, "status"),
        priority: field(block, "priority"),
        summary: field(block, "summary"),
        milestone: field(block, "milestone"),
        archived: entry.sub.contains("archive"),
        file: entry.rel_path.clone(),
        aka: list_field(block, "aka"),
        links: links_of(block, body, &parent),
        produced_by: field(block, "produced_by"),
        informs: list_field(block, "informs"),
        history: with_created(history_events(body), block, &title),
        body: jstext::trim(body).to_string(),
        front: front_fields(block),
        id,
        title,
        parent,
    }
}

/// Reads one store file.
pub fn read_row(ai_dir: &str, entry: &StoreFile, key: &str) -> io::Result<Row> {
    let path = jspath::join(jspath::Style::native(), &[ai_dir, &entry.rel_path]);
    Ok(row_of(&String::from_utf8_lossy(&fs::read(Path::new(&path))?), entry, key))
}
