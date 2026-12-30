//! The questions the maintainer asked and their answers, across every project, one page of the matches at a time.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use hook_reply_rules::asked_store::{counts_of, mark_seen, question_counts, read_state, Counts, Record, State};
use hook_reply_rules::project_name::readable_name;
use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_base::local_files;
use kit_store::js::{date_parse, iso_string};
use kit_store::questions::js::utf16_prefix;
use kit_store::tickets::js_text::locale_compare;
use serde_json::{json, Value};

use crate::projects::Project;
use crate::reply::{Fault, Reply};
use crate::request::Request;
use crate::{now_ms, Web};

/// A clock that runs a little ahead of this one still names a time that is past.
const AHEAD_MS: i64 = 60_000;
const SEARCH_UNITS: usize = 200;
const PAGE_SIZES: [usize; 4] = [10, 25, 50, 100];
const PAGE_SIZE: usize = 25;
const STATUSES: [&str; 5] = ["open", "answered", "unseen", "dismissed", "all"];

/// The log's size and time of change; none before the first question.
pub type Mark = Option<(u64, SystemTime)>;

pub fn mark_of(dir: &str) -> Mark {
    let log = local_files::metadata(&jspath::join(Style::native(), &[dir, "events.jsonl"])).ok()?;
    Some((log.len(), log.modified().ok()?))
}

/// The questions as last read, and the text of each in lower case for the search.
struct Read {
    dir: String,
    mark: Mark,
    state: State,
    texts: Vec<String>,
}

/// Kept until the log changes, so a page of a few thousand questions is cut from memory.
#[derive(Default)]
pub struct Held(Mutex<Option<Arc<Read>>>);

impl Held {
    fn read(&self, dir: &str) -> Arc<Read> {
        let mark = mark_of(dir);
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(read) = held.as_ref().filter(|read| read.mark == mark && read.dir == dir) {
            return Arc::clone(read);
        }
        let state = read_state(dir);
        let text = |one: &Record| {
            let answers = one.answers.iter().map(|answer| answer.text.as_str());
            [one.words.as_str(), &one.message].into_iter().chain(answers).collect::<Vec<_>>().join("\n").to_lowercase()
        };
        let texts = state.records.iter().map(text).collect();
        Arc::clone(held.insert(Arc::new(Read { dir: dir.to_string(), mark, state, texts })))
    }
}

pub fn counts_value(counts: &Counts) -> Value {
    json!({
        "open": counts.open, "answered": counts.answered, "dismissed": counts.dismissed, "total": counts.total,
        "unseen": counts.unseen, "seenUpTo": counts.seen_up_to,
    })
}

fn is_unseen(one: &Record, state: &State) -> bool {
    one.answers.last().map_or("", |answer| &answer.at) > state.seen_up_to.as_str()
}

fn shaped(one: &Record, state: &State, label: &str) -> Value {
    let answers: Vec<Value> = one.answers.iter().map(|answer| json!({ "at": answer.at, "by": answer.by, "text": answer.text })).collect();
    let dismissed = one.dismissed.as_ref().map(|dismissed| json!({ "at": dismissed.at, "reason": dismissed.reason }));
    json!({
        "id": one.id, "asked": one.asked, "project": one.project, "projectName": label, "words": one.words, "message": one.message,
        "status": one.status(), "answers": answers, "dismissed": dismissed, "unseen": is_unseen(one, state),
    })
}

fn fits(one: &Record, state: &State, status: Option<&str>) -> bool {
    match status {
        Some("all") => true,
        Some("unseen") => is_unseen(one, state),
        Some(status) => one.status() == status,
        None => one.status() != "dismissed",
    }
}

/// One project's questions in the list of them.
struct Entry<'a> {
    name: &'a str,
    label: String,
    total: usize,
    open: usize,
}

pub fn list(web: &Web, asked: &Request) -> Result<Reply, Fault> {
    let status = asked.asked("status");
    if status.is_some_and(|status| !STATUSES.contains(&status)) {
        return Err(Fault::request(format!("status must be one of {}", STATUSES.join(", "))));
    }
    let labels: HashMap<String, String> = Project::all(&web.settings.env).into_iter().map(|one| (one.name.clone(), one.display_name())).collect();
    let number = |name: &str| asked.asked(name).and_then(|text| trim(text).parse::<usize>().ok()).filter(|number| *number > 0);
    let size = number("pageSize").filter(|size| PAGE_SIZES.contains(size)).unwrap_or(PAGE_SIZE);
    let read = web.questions.read(&web.asked());
    let needle = utf16_prefix(trim(asked.asked("q").unwrap_or_default()), SEARCH_UNITS).to_lowercase();
    let wanted = asked.all_asked("project");

    let mut projects: Vec<Entry> = Vec::new();
    let mut matched: Vec<(&Record, usize)> = Vec::new();
    for (one, text) in read.state.records.iter().zip(&read.texts) {
        let at = projects.iter().position(|entry| entry.name == one.project).unwrap_or_else(|| {
            let label = labels.get(&one.project).cloned().unwrap_or_else(|| readable_name(&one.project));
            projects.push(Entry { name: &one.project, label, total: 0, open: 0 });
            projects.len() - 1
        });
        projects[at].total += 1;
        projects[at].open += usize::from(one.status() == "open");
        if (wanted.is_empty() || wanted.contains(&one.project)) && fits(one, &read.state, status) && text.contains(&needle) {
            matched.push((one, at));
        }
    }
    let pages = matched.len().div_ceil(size).max(1);
    let page = number("page").unwrap_or(1).min(pages);
    let records: Vec<Value> = matched.iter().skip((page - 1) * size).take(size).map(|(one, at)| shaped(one, &read.state, &projects[*at].label)).collect();
    projects.sort_by(|a, b| locale_compare(&a.label, &b.label));
    let projects: Vec<Value> = projects.iter().map(|entry| json!({ "name": entry.name, "label": entry.label, "total": entry.total, "open": entry.open })).collect();
    let count = records.len();
    let data = json!({
        "records": records, "total": matched.len(), "page": page, "pageSize": size, "pages": pages,
        "counts": counts_value(&counts_of(&read.state)), "projects": projects,
    });
    Ok(Reply::data(data, json!({ "count": count })))
}

pub fn counts(web: &Web) -> Reply {
    Reply::data(counts_value(&question_counts(&web.asked())), json!({}))
}

/// Every answer up to a time counts as seen.
pub fn seen(web: &Web, asked: &Request) -> Result<Reply, Fault> {
    let at = asked.sent("upTo").and_then(|text| date_parse(&text, 0)).filter(|at| *at <= now_ms() + AHEAD_MS);
    let at = at.ok_or_else(|| Fault::request("upTo must be an ISO time that is not in the future"))?;
    mark_seen(&web.asked(), &iso_string(at)).map_err(|why| Fault::from(why.to_string()))?;
    Ok(Reply::written(counts_value(&question_counts(&web.asked()))))
}
