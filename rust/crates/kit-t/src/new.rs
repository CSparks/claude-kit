//! A new ticket (scaffoldNew of scripts/t.mjs, with scripts/t-draft.mjs, scripts/t-dedup.mjs and
//! scripts/t/regression-links.mjs). It is refused when an open ticket's title says the same work.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_store::cache::similar::{similar, terms, Similar};
use kit_store::command::{file_error, Call};
use kit_store::tickets::frontmatter::scalar;
use kit_store::tickets::id_utils::{file_for_id, id_exists};
use kit_store::tickets::md_body::stamp;

use crate::config::{self, Config};
use crate::item_file::write;
use crate::pattern::pattern;
use crate::reserve::reserve;
use crate::status::seconds_iso;
use crate::{cap_text, key_of, link, thrown, Done, Stop, Task};

const TICKETS: &str = "tickets";
const REGRESSION: &str = "regression";
const PRIORITY: &str = "medium";
const OPEN: [&str; 3] = ["todo", "doing", "review"];
/// A title that scores this much and shares this many words with the new one is likely the same work.
const SAME_WORK_SCORE: f64 = 20.0;
const SHARED_WORDS: usize = 2;
const LISTED: usize = 3;

/// The relation each option of a regression fills, and what it takes.
const CAUSES: [(&str, &str, &str); 2] =
    [("regressedFrom", "regressed_from", "--regressed-from <original ticket id>"), ("causingCommit", "causing_commit", "--causing-commit <sha>")];

/// The parts of a ticket a draft can hold, each "" when it does not.
#[derive(Default)]
struct Draft {
    description: String,
    criteria: String,
    plan: String,
    notes: String,
}

fn draft(text: &str) -> Draft {
    if !pattern!(r"(?im)^##[ \t]+(Description|Acceptance Criteria|Plan|Notes)[ \t]*$").is_match(text) {
        return Draft { description: trim(text).to_string(), ..Draft::default() };
    }
    let mut out = Draft::default();
    let mut part = Some(&mut out.description);
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let heading = pattern!(r"^##[ \t]+(\S|\S[^\n]*?\S)[ \t]*$").captures(line).map(|found| found[1].to_lowercase());
        match heading.as_deref() {
            Some("description") => part = Some(&mut out.description),
            Some("acceptance criteria") => part = Some(&mut out.criteria),
            Some("plan") => part = Some(&mut out.plan),
            Some("notes") => part = Some(&mut out.notes),
            Some("history") => part = None,
            _ => {
                if let Some(part) = part.as_mut() {
                    part.push_str(line);
                    part.push('\n');
                }
            }
        }
    }
    let [description, criteria, plan, notes] = [&out.description, &out.criteria, &out.plan, &out.notes].map(|part| trim(part).to_string());
    Draft { description, criteria, plan, notes }
}

/// The open tickets that look like the same work. A database that does not answer names none.
fn duplicates(task: &mut Task, title: &str) -> Vec<Similar> {
    task.level();
    let key = key_of(&task.root);
    let scopes: Vec<&str> = Some(key.as_str()).filter(|key| !key.is_empty()).into_iter().collect();
    let mine = terms(title);
    let shares = |other: &str| {
        let mut words = terms(other);
        words.sort();
        words.dedup();
        words.iter().filter(|word| mine.contains(word)).count() >= SHARED_WORDS
    };
    let mut hits = similar(&task.call.env, TICKETS, &scopes, title).unwrap_or_default();
    hits.retain(|hit| OPEN.contains(&hit.status.as_str()) && hit.score >= SAME_WORK_SCORE && shares(&hit.title));
    hits.truncate(LISTED);
    hits
}

fn refusal(title: &str, hits: &[Similar]) -> String {
    let mut lines = vec![format!("t new: refusing — {} open ticket(s) look like the same work as \"{title}\":", hits.len())];
    lines.extend(hits.iter().map(|hit| format!("  {} [{}] {}", hit.id, hit.status, hit.title)));
    lines.push("Read them. Same work: comment on or extend the existing ticket instead.".to_string());
    lines.push("Genuinely different: re-run with --not-dup <id,...> naming the items you checked (recorded in the new ticket's Notes).".to_string());
    lines.join("\n")
}

/// Both links a regression has to name, checked; none for another type.
fn causes(task: &Task, kind: &str) -> Result<Vec<(&'static str, String)>, String> {
    if kind != REGRESSION {
        return Ok(Vec::new());
    }
    let missing: Vec<&str> = CAUSES.iter().filter(|(flag, ..)| task.flags.text(flag).is_none()).map(|(.., said)| *said).collect();
    if !missing.is_empty() {
        return Err(format!("t new {REGRESSION}: requires {}", missing.join(" and ")));
    }
    let named = CAUSES.map(|(flag, rel, _)| (rel, task.flags.text(flag).unwrap_or_default().to_string()));
    for (rel, target) in &named {
        link::check("link", rel, target)?;
    }
    Ok(named.into())
}

fn checked(config: &Config, kind: &str, title: &str, priority: Option<&str>) -> Result<String, String> {
    if kind.is_empty() {
        return Err("t new: a <type> is required".to_string());
    }
    let has = |list: &[String], word: &str| list.iter().any(|known| known == word);
    if !config.classifications.is_empty() && !has(&config.classifications, kind) {
        return Err(format!("t new: unknown type '{kind}' (config.classifications: {})", config.classifications.join(", ")));
    }
    if !config.ticket_types.is_empty() && !has(&config.ticket_types, kind) {
        let route = config.routes.get(kind).map_or("", String::as_str);
        return Err(format!(
            "t new: '{kind}' is not a ticket type — config.classifications routes it to '{route}', not the ticket board. Ticket types: {}. To file this one: cap {kind} \"…\", and triage routes it to {route}.",
            config.ticket_types.join(", ")
        ));
    }
    if trim(title).is_empty() {
        return Err("t new: a non-empty \"<title>\" is required".to_string());
    }
    if title.contains(['\n', '\r']) {
        return Err("t new: a title is a single line — put the detail in the Description".to_string());
    }
    let own = || config.type_priority.get(kind).cloned().unwrap_or_else(|| PRIORITY.to_string());
    let priority = priority.map_or_else(own, |given| trim(given).to_string());
    if !has(&config.priorities, &priority) {
        return Err(format!("t new: unknown priority '{priority}' (config.priorities: {})", config.priorities.join(", ")));
    }
    Ok(priority)
}

fn or(text: String, otherwise: &str) -> String {
    if text.is_empty() { otherwise.to_string() } else { text }
}

fn scaffold(task: &Task, kind: &str, title: &str, description: &str) -> Result<(String, String), String> {
    let apart = task.flags.list("notDup");
    write_ticket(task.call, &task.root, &Wish { kind, title, description, priority: task.flags.text("priority"), apart: &apart })
}

/// What a new ticket says.
#[derive(Default)]
pub struct Wish<'a> {
    pub kind: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    /// The type's own without one.
    pub priority: Option<&'a str>,
    /// The ids checked and judged different work.
    pub apart: &'a [String],
}

/// Writes a ticket into the store of the project at `root`: its id and its file.
pub fn write_ticket(call: &Call, root: &str, wish: &Wish) -> Result<(String, String), String> {
    let ai = jspath::join(Style::native(), &[root, ".ai"]);
    let (kind, title) = (wish.kind, wish.title);
    let priority = checked(&config::read(&ai), kind, title, wish.priority)?;
    let Draft { description, criteria, plan, notes } = draft(wish.description);
    let id = reserve(call, root, TICKETS)?;
    let folder = jspath::join(Style::native(), &[&ai, TICKETS]);
    let path = jspath::join(Style::native(), &[&folder, &format!("{id}-{}.md", cap_text::slug(title, "ticket"))]);
    if id_exists(Path::new(&ai), &id).map_err(|why| why.to_string())? {
        let holder = file_for_id(Path::new(&ai), &id).map_err(|why| why.to_string())?;
        return Err(format!("t new: refusing to create '{id}' — that id already exists ({holder})"));
    }
    let apart = if wish.apart.is_empty() { String::new() } else { format!("Checked as possible duplicates and judged different work (--not-dup): {}", wish.apart.join(", ")) };
    let notes = [apart, notes].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n");
    let notes = if notes.is_empty() { notes } else { format!("\n## Notes\n{notes}\n") };
    let (title, now, at) = (trim(title), seconds_iso(call.now_ms), stamp(call.now_ms));
    let label = scalar(title);
    let (description, criteria, plan) = (or(description, "<!-- what and why — fill in via Edit -->"), or(criteria, "- [ ]"), or(plan, "1."));
    std::fs::create_dir_all(&folder).map_err(|why| file_error(&why, "mkdir", &folder))?;
    let text = format!(
        "---
id: {id}
title: {label}
type: {kind}
status: todo
priority: {priority}
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: {now}
updated: {now}
---

## Description
{description}

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
{criteria}

## Plan
{plan}
{notes}
## History
- [{at}] (created) {kind} — {title}
"
    );
    write(call, &path, &text).map(|()| (id, path))
}

pub fn new(task: &mut Task) -> Done {
    let (kind, title) = (task.word(0).to_string(), task.words(1));
    let description = task.file_text()?.or_else(|| task.flags.text("description").map(str::to_string)).unwrap_or_default();
    let causes = causes(task, &kind).map_err(Stop::failed)?;
    if task.flags.list("notDup").is_empty() && !trim(&title).is_empty() {
        let hits = duplicates(task, &title);
        if !hits.is_empty() {
            return Err(Stop::failed(refusal(&title, &hits)));
        }
    }
    let (id, path) = scaffold(task, &kind, &title, &description).map_err(thrown)?;
    for (rel, target) in causes {
        link::link(task.call, &task.root, &id, rel, &target).map_err(thrown)?;
    }
    let path = task.relative(&path);
    task.say(format!("new: {id} -> {path}"));
    task.refresh();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_with_headings_fills_the_parts_and_plain_words_the_description() {
        let whole = draft("lead\n## Acceptance criteria\r\n- [ ] a\r\n- [ ] b\r\n## Other\nx\n## History\ngone\n## Notes\nn\n");
        assert_eq!((whole.description.as_str(), whole.criteria.as_str(), whole.plan.as_str(), whole.notes.as_str()), ("lead", "- [ ] a\n- [ ] b\n## Other\nx", "", "n"));
        assert_eq!(draft(" ## Other\nx ").description, "## Other\nx");
    }
}
