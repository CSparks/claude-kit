//! `t revise`: changes a decision (scripts/t-revise.mjs). A draft, every part of it optional, replaces the frontmatter lines it
//! has and, when it has one, the body; an option wins over the draft. The id never changes.

use kit_base::jspath::{self, Style};
use kit_base::jstext::{is_space, trim};
use kit_store::t_session::decision_note::{note_decision, REVISED};
use kit_store::tickets::frontmatter::{field, scalar, split_frontmatter, Split};

use super::decide::WHY;
use super::quotes::rejected_answer_problem;
use super::support::{marked, marked_decision, marked_title, title_problem, told, DECISION};
use super::{amends, body_of, cut, folder, is_date, is_named, names, today};
use crate::item_file::{read, write};
use crate::pattern::pattern;
use crate::{thrown, usage, Done, Stop, Task};

const DRAFT_KEYS: [&str; 10] = ["title", "summary", "date", "supersedes", "amends", "source", "status", "promoted", "implemented_by", "no_work"];

/// The frontmatter lines to write, each key once in the order it first came.
#[derive(Default)]
struct Fields(Vec<(&'static str, String)>);

impl Fields {
    fn get(&self, key: &str) -> Option<&str> {
        self.0.iter().find(|(known, _)| *known == key).map(|(_, value)| value.as_str())
    }

    fn set(&mut self, key: &'static str, value: impl Into<String>) {
        match self.0.iter_mut().find(|(known, _)| *known == key) {
            Some((_, held)) => *held = value.into(),
            None => self.0.push((key, value.into())),
        }
    }
}

fn file_of(root: &str, id: &str) -> Result<String, String> {
    if !pattern!(r"^[A-Za-z][A-Za-z0-9]*-D\d+$").is_match(id) {
        return Err(format!("t revise: '{id}' is not a decision id (KEY-D###)"));
    }
    let folder = folder(root);
    let file = names(&folder)?.into_iter().find(|file| file.ends_with(".md") && is_named(file, id));
    file.map(|file| jspath::join(Style::native(), &[&folder, &file])).ok_or_else(|| format!("t revise: no decision {id} in {folder}"))
}

fn from_draft(text: &str) -> (Fields, String) {
    let parts = split_frontmatter(text);
    let mut fields = Fields::default();
    for key in DRAFT_KEYS {
        let value = parts.map_or_else(String::new, |parts| field(parts.fm, key));
        if !trim(&value).is_empty() {
            fields.set(key, trim(&value));
        }
    }
    (fields, body_of(parts.map_or(text, |parts| parts.rest)).to_string())
}

/// The links of the options to the decisions this one replaces, whole or by a clause.
fn set_links(task: &Task, id: &str, front: &str, fields: &mut Fields) -> Result<(), String> {
    let held = |fields: &Fields, key: &str| fields.get(key).map_or_else(|| field(front, key), str::to_string);
    if let Some(added) = task.flags.text("supersedes") {
        if added.contains('#') {
            return Err("t revise: --supersedes links a whole decision; a clause is --amends <KEY-D####N>".to_string());
        }
        for other in amends::ids(added) {
            if other == id {
                return Err(format!("t revise: {id} cannot supersede itself"));
            }
            file_of(&task.root, &other)?;
        }
        let kept: Vec<String> = held(fields, "supersedes").split(is_space).map(str::to_string).collect();
        let mut all: Vec<String> = Vec::new();
        for one in kept.into_iter().chain(amends::ids(added)).filter(|one| !one.is_empty()) {
            if !all.contains(&one) {
                all.push(one);
            }
        }
        fields.set("supersedes", all.join(" "));
    }
    if let Some(gone) = task.flags.text("dropSupersedes") {
        let before = held(fields, "supersedes");
        let left = amends::without(&before, gone);
        if left == trim(&before) {
            return Err(format!("t revise: {id} supersedes nothing named '{gone}'"));
        }
        fields.set("supersedes", left);
    }
    if let Some(added) = task.flags.text("amends") {
        amends::check(added, id, |other| file_of(&task.root, other).is_ok())?;
        fields.set("amends", amends::joined(&held(fields, "amends"), added));
    }
    Ok(())
}

/// Judges a new title, summary or body by the words the decision will quote, and returns the body to write. A change of none
/// of them is not judged.
fn supported(task: &mut Task, parts: &Split, fields: &mut Fields, body: &str) -> Result<String, String> {
    let quoting = if body.is_empty() { parts.rest } else { body };
    let given = fields.get("title").map(str::to_string);
    let title = given.unwrap_or_else(|| if body.is_empty() { String::new() } else { field(parts.fm, "title") });
    if let Some(problem) = title_problem(&title, quoting) {
        return Err(format!("t revise: {problem}"));
    }
    let new_title = marked_title(&title, quoting);
    if new_title.text != title {
        fields.set("title", new_title.text.as_str());
    }
    let summary = marked(fields.get("summary").unwrap_or_default(), quoting);
    if !summary.parts.is_empty() {
        fields.set("summary", summary.text.as_str());
    }
    let decision = marked_decision(body);
    if let Some(told) = told("t revise", &[&new_title, &summary, &decision]) {
        task.warn(told);
    }
    Ok(decision.text)
}

fn set_line(lines: &mut Vec<String>, key: &str, value: &str) {
    let line = format!("{key}: {value}");
    match lines.iter_mut().find(|held| held.strip_prefix(key).is_some_and(|rest| rest.starts_with(':'))) {
        Some(held) => *held = line,
        None => lines.push(line),
    }
}

/// What a decision says, apart from the day it was revised and its line ends.
fn content(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    pattern!(r"(?m)^revised:[^\n\r\x{2028}\x{2029}]*\n").replace(&text, "").trim_end_matches(is_space).to_string()
}

/// Changes the decision; its file and the names of what changed.
fn change(task: &mut Task, id: &str, draft: &str) -> Result<(String, Vec<String>), String> {
    let path = file_of(&task.root, id)?;
    let text = read(&path)?;
    let parts = split_frontmatter(&text).ok_or_else(|| format!("t revise: {id} has no frontmatter block"))?;
    let (mut fields, body) = from_draft(draft);
    set_links(task, id, parts.fm, &mut fields)?;
    for (key, value) in [("status", task.flags.text("statusTo")), ("summary", task.flags.raw("summary")), ("promoted", task.flags.text("promoted"))] {
        if let Some(value) = value {
            fields.set(key, value);
        }
    }
    let (ticket, no_work) = (task.flags.text("ticket"), task.flags.text("noWork"));
    if ticket.is_some() && no_work.is_some() {
        return Err("t revise: --ticket and --no-work are exclusive".to_string());
    }
    if let Some(ticket) = ticket {
        task.item_path(ticket).ok_or_else(|| format!("t revise: ticket {ticket} is not in the store"))?;
        fields.set("implemented_by", ticket);
    }
    if let Some(why) = no_work {
        fields.set("no_work", why);
    }
    if fields.0.is_empty() && body.is_empty() {
        return Err("t revise: nothing to change (give --status, --summary, --promoted, --ticket, --no-work, --supersedes, --amends, --drop-supersedes or --file)".to_string());
    }
    if let Some(date) = fields.get("date").filter(|date| !is_date(date)) {
        return Err(format!("t revise: date '{date}' is not YYYY-MM-DD"));
    }
    if !body.is_empty() && !(body.contains(DECISION) && body.contains(WHY)) {
        return Err("t revise: a replacement body needs **Decision:** and **Why:** paragraphs".to_string());
    }
    if let Some(problem) = rejected_answer_problem(&body) {
        return Err(format!("t revise: {problem}"));
    }
    let written = supported(task, &parts, &mut fields, &body)?;

    let now = task.call.now_ms;
    let mut lines: Vec<String> = parts.fm.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()).collect();
    for (key, value) in &fields.0 {
        set_line(&mut lines, key, &scalar(value));
    }
    set_line(&mut lines, "revised", &today(now));
    let front = lines.join("\n");
    let next = format!("---\n{front}\n---{}", if body.is_empty() { parts.rest.to_string() } else { format!("\n\n{written}\n") });
    write(task.call, &path, &next)?;
    if content(&next) != content(&text) {
        let title = field(&front, "title");
        match note_decision(&task.root, REVISED, id, trim(&title), now, &task.call.env) {
            Ok(line) => task.say(line),
            Err(why) => task.warn(format!("ACTION REQUIRED: the revise is stored, but the anchor note for {id} is missing ({why}). Run: t session \"revised {id}: {}\"", trim(&title))),
        }
    }
    let changed = fields.0.into_iter().map(|(key, _)| key).chain((!body.is_empty()).then_some("body"));
    Ok((path, changed.map(str::to_string).collect()))
}

pub fn revise(task: &mut Task) -> Done {
    let id = task.word(0).to_string();
    if id.is_empty() {
        return Err(Stop::misused(usage::REVISE));
    }
    let draft = task.file_text()?.unwrap_or_default();
    cut("t revise", &draft).into_iter().for_each(|line| task.warn(line));
    let (path, changed) = change(task, &id, &draft).map_err(thrown)?;
    task.refresh();
    let path = task.relative(&path);
    task.say(format!("revise: {id} changed {} -> {path}", changed.join(", ")));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_gives_the_lines_and_the_body_it_has() {
        let (fields, body) = from_draft("---\nid: ZZ-D9\nstatus: accepted\ntitle: \nsummary: s\n---\n\nnew \n");
        assert_eq!(fields.0, [("summary", "s".to_string()), ("status", "accepted".to_string())]);
        assert_eq!(body, "\nnew");
        assert_eq!(from_draft("only text").1, "only text");
        assert!(from_draft("").0 .0.is_empty());
    }

    #[test]
    fn the_day_of_a_revision_is_no_content() {
        assert_eq!(content("---\r\na: 1\r\nrevised: 2026-01-01\r\n---\r\nx\r\n\r\n"), content("---\na: 1\n---\nx"));
        assert_ne!(content("a: 1"), content("a: 2"));
    }
}
