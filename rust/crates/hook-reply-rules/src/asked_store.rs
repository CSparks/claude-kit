//! The questions the maintainer asks and the answers given (hooks/lib/asked-store.mjs): one append-only log of events
//! for every project and session, a line per event, so sessions never rewrite one another and a changed answer is a new
//! line. A failed write is returned, so a caller can read the same message again.

use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Write};

use kit_base::iso_time::{date_parse, iso_string};
use kit_base::jspath::{self, Style};
use kit_base::{jsjson, jstext, Env};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use crate::asked_notice::AskedRecord;
use crate::asked_scan::NewQuestion;
use crate::js::{first_units, squash, units_len};

const DIR_NAME: &str = "claude-kit-asked";
const EVENTS: &str = "events.jsonl";
const CONFIG: &str = "config.json";
const PAGE: &str = "index.html";
const HOME_ENV: &str = "CLAUDE_HOME";
const MAX_WORDS: usize = 600;
const MAX_MESSAGE: usize = 4000;
const MAX_ANSWER: usize = 1500;
const UNSEEN_WINDOW_MS: i64 = 48 * 60 * 60 * 1000;
const ID_RANDOM_MASK: u64 = 0xffff;
const KEY_CHARS: usize = 16;
const NO_SESSION: &str = "nosession";
const BACKFILL: &str = "backfill";
const ID_BASE: u64 = 36;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub at: String,
    /// The session that gave it.
    pub by: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dismissed {
    pub at: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    pub asked: String,
    pub project: String,
    pub session: String,
    pub key: String,
    pub words: String,
    pub message: String,
    pub source: String,
    pub answers: Vec<Answer>,
    pub dismissed: Option<Dismissed>,
    /// When a reply last announced its answers, "" never.
    pub told_at: String,
}

impl Record {
    pub fn status(&self) -> &'static str {
        match (self.answers.is_empty(), &self.dismissed) {
            (false, _) => "answered",
            (true, Some(_)) => "dismissed",
            (true, None) => "open",
        }
    }

    /// What the notices read of this record.
    pub fn notice(&self) -> AskedRecord<'_> {
        AskedRecord {
            id: &self.id,
            words: &self.words,
            project: &self.project,
            answer: self.answers.last().map_or("", |a| &a.text),
        }
    }

    fn newest_answer(&self) -> &str {
        self.answers.last().map_or("", |a| &a.at)
    }

    fn activity(&self) -> &str {
        [self.newest_answer(), self.dismissed.as_ref().map_or("", |d| &d.at)]
            .into_iter()
            .find(|at| !at.is_empty())
            .unwrap_or(&self.asked)
    }

    fn rank(&self) -> u8 {
        match self.status() {
            "open" => 0,
            "answered" => 1,
            _ => 2,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Open ones first, then the answered and the dismissed, each newest first.
    pub records: Vec<Record>,
    pub seen_up_to: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counts {
    pub open: usize,
    pub answered: usize,
    pub dismissed: usize,
    pub total: usize,
    /// Answered after the list was last marked seen.
    pub unseen: usize,
    pub seen_up_to: String,
}

pub fn asked_dir(env: &Env) -> String {
    let home = match env.non_empty(HOME_ENV) {
        Some(home) => home.to_string(),
        None => jspath::join(Style::native(), &[&env.home_dir(), ".claude"]),
    };
    jspath::join(Style::native(), &[&home, DIR_NAME])
}

fn path(dir: &str, name: &str) -> String {
    jspath::join(Style::native(), &[dir, name])
}

fn append(dir: &str, event: &Value) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let line = format!("{}\n", jstext::to_json(event));
    OpenOptions::new().append(true).create(true).open(path(dir, EVENTS))?.write_all(line.as_bytes())
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn apply(event: &Value, state: &mut State, by_id: &mut HashMap<String, usize>) {
    let kind = event.get("t").and_then(Value::as_str).unwrap_or("");
    let at = text(event, "at");
    let id = event.get("id").and_then(Value::as_str);
    let index = id.and_then(|id| by_id.get(id).copied());
    match (kind, index) {
        ("asked", None) => {
            let Some(id) = id else { return };
            by_id.insert(id.to_string(), state.records.len());
            state.records.push(Record {
                id: id.to_string(),
                asked: at,
                project: text(event, "project"),
                session: text(event, "session"),
                key: text(event, "key"),
                words: text(event, "words"),
                message: text(event, "message"),
                source: text(event, "source"),
                ..Record::default()
            });
        }
        ("answered", Some(i)) => {
            state.records[i].answers.push(Answer { at, by: text(event, "session"), text: text(event, "text") });
        }
        ("dismissed", Some(i)) => state.records[i].dismissed = Some(Dismissed { at, reason: text(event, "reason") }),
        ("project", Some(i)) => state.records[i].project = text(event, "project"),
        ("told", _) => {
            for told in event.get("ids").and_then(Value::as_array).into_iter().flatten() {
                let Some(&i) = told.as_str().and_then(|id| by_id.get(id)) else { continue };
                if at > state.records[i].told_at {
                    state.records[i].told_at = at.clone();
                }
            }
        }
        ("seen", _) if at > state.seen_up_to => state.seen_up_to = at,
        _ => {}
    }
}

pub fn read_state(dir: &str) -> State {
    let bytes = fs::read(path(dir, EVENTS)).unwrap_or_default();
    let mut state = State::default();
    let mut by_id = HashMap::new();
    for line in String::from_utf8_lossy(&bytes).split('\n') {
        if let Ok(event) = jsjson::parse(line) {
            apply(&event, &mut state, &mut by_id);
        }
    }
    state.records.sort_by(|a, b| a.rank().cmp(&b.rank()).then_with(|| b.activity().cmp(a.activity())));
    state
}

fn key_of(session: &str, words: &str) -> String {
    let normalized = squash(&words.to_lowercase());
    let digest = Sha1::digest(format!("{session}\n{normalized}").as_bytes());
    let mut hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    hex.truncate(KEY_CHARS);
    hex
}

fn base36(mut value: u64) -> String {
    let mut digits = Vec::new();
    loop {
        digits.extend(char::from_digit((value % ID_BASE) as u32, ID_BASE as u32));
        value /= ID_BASE;
        if value == 0 {
            break;
        }
    }
    digits.iter().rev().collect()
}

/// `qa-`, the time in base 36 and four random hex digits.
fn new_id(at: &str) -> String {
    let time = date_parse(at, 0).map_or_else(|| "NaN".to_string(), |ms| base36(ms.max(0) as u64));
    // Each `RandomState` carries fresh random keys.
    let random = RandomState::new().build_hasher().finish() & ID_RANDOM_MASK;
    format!("qa-{time}{random:04x}")
}

/// Records one question; `None` when that session already has the same words.
pub fn add_question(dir: &str, question: &NewQuestion, now_ms: i64) -> io::Result<Option<Record>> {
    let key = key_of(question.session, question.words);
    if read_state(dir).records.iter().any(|r| r.key == key) {
        return Ok(None);
    }
    let at = question.at.clone().unwrap_or_else(|| iso_string(now_ms));
    let message = if question.message.is_empty() { question.words } else { question.message };
    let record = Record {
        id: new_id(&at),
        asked: at,
        project: question.project.to_string(),
        session: question.session.to_string(),
        key,
        words: first_units(question.words, MAX_WORDS).to_string(),
        message: first_units(message, MAX_MESSAGE).to_string(),
        source: question.source.to_string(),
        ..Record::default()
    };
    let event = json!({
        "t": "asked", "id": record.id, "at": record.asked, "project": record.project, "session": record.session,
        "key": record.key, "words": record.words, "message": record.message, "source": record.source,
    });
    append(dir, &event)?;
    Ok(Some(record))
}

/// The record with that id, or the only one whose id starts with it.
fn resolve(dir: &str, id_or_prefix: &str) -> Result<Record, String> {
    let records = read_state(dir).records;
    if let Some(exact) = records.iter().find(|r| r.id == id_or_prefix) {
        return Ok(exact.clone());
    }
    let matches: Vec<&Record> = records.iter().filter(|r| r.id.starts_with(id_or_prefix)).collect();
    match matches[..] {
        [only] => Ok(only.clone()),
        [] => Err(format!("no question \"{id_or_prefix}\"; asked list shows them")),
        _ => Err(format!("\"{id_or_prefix}\" matches {} questions; give more of the id", matches.len())),
    }
}

/// Appends the event `make` builds for the record, and reads the record back.
fn change(dir: &str, id_or_prefix: &str, make: impl FnOnce(&str) -> Value) -> Result<Record, String> {
    let record = resolve(dir, id_or_prefix)?;
    append(dir, &make(&record.id)).map_err(|e| e.to_string())?;
    resolve(dir, &record.id)
}

/// Adds an answer after the earlier ones.
pub fn answer_question(dir: &str, id_or_prefix: &str, answer: &str, session: &str, at: &str) -> Result<Record, String> {
    let answer = jstext::trim(answer);
    if answer.is_empty() {
        return Err("the answer is empty; write it in plain words, a few sentences".to_string());
    }
    let length = units_len(answer);
    if length > MAX_ANSWER {
        return Err(format!("the answer is {length} characters; keep it to a few plain sentences (under {MAX_ANSWER})"));
    }
    change(dir, id_or_prefix, |id| json!({ "t": "answered", "id": id, "at": at, "session": session, "text": answer }))
}

/// "This was not a question."
pub fn dismiss_question(dir: &str, id_or_prefix: &str, reason: &str, session: &str, at: &str) -> Result<Record, String> {
    let reason = if reason.is_empty() { "not a question" } else { reason };
    let reason = first_units(reason, MAX_WORDS).to_string();
    change(dir, id_or_prefix, |id| json!({ "t": "dismissed", "id": id, "at": at, "session": session, "reason": reason }))
}

/// Files the record under another project.
pub fn set_project(dir: &str, id_or_prefix: &str, project: &str, at: &str) -> Result<Record, String> {
    change(dir, id_or_prefix, |id| json!({ "t": "project", "id": id, "at": at, "project": jstext::trim(project) }))
}

/// Every answer up to `at` counts as seen.
pub fn mark_seen(dir: &str, at: &str) -> io::Result<()> {
    append(dir, &json!({ "t": "seen", "at": at }))
}

/// Those answers count as announced.
pub fn mark_told(dir: &str, ids: &[&str], session: &str, at: &str) -> io::Result<()> {
    append(dir, &json!({ "t": "told", "ids": ids, "at": at, "session": session }))
}

/// The answered records `session` asked (by project when a record has no session) whose newest answer no reply has
/// announced, oldest answer first. Backfilled ones were answered in the conversation.
pub fn unannounced(dir: &str, session: &str, project: &str, now_ms: i64) -> Vec<Record> {
    let asked_here = |r: &Record| {
        if r.session.is_empty() || r.session == NO_SESSION {
            r.project == project
        } else {
            r.session == session
        }
    };
    let recent = |r: &Record| date_parse(r.newest_answer(), 0).is_some_and(|at| now_ms - at <= UNSEEN_WINDOW_MS);
    let mut records: Vec<Record> = read_state(dir)
        .records
        .into_iter()
        .filter(|r| asked_here(r) && r.source != BACKFILL && !r.answers.is_empty())
        .filter(|r| r.newest_answer() > r.told_at.as_str() && recent(r))
        .collect();
    records.sort_by(|a, b| a.newest_answer().cmp(b.newest_answer()));
    records
}

pub fn open_for(dir: &str, session: &str) -> Vec<Record> {
    read_state(dir).records.into_iter().filter(|r| r.session == session && r.status() == "open").collect()
}

pub fn counts_of(state: &State) -> Counts {
    let count = |status| state.records.iter().filter(|r| r.status() == status).count();
    Counts {
        open: count("open"),
        answered: count("answered"),
        dismissed: count("dismissed"),
        total: state.records.len(),
        unseen: state.records.iter().filter(|r| r.newest_answer() > state.seen_up_to.as_str()).count(),
        seen_up_to: state.seen_up_to.clone(),
    }
}

pub fn question_counts(dir: &str) -> Counts {
    counts_of(&read_state(dir))
}

/// One line for a session start, "" when there is nothing to say; `place` is the address of the question list.
pub fn summary_line(dir: &str, place: Option<&str>) -> String {
    let Counts { open, unseen, .. } = question_counts(dir);
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let mut parts = Vec::new();
    if unseen > 0 {
        parts.push(format!("{unseen} answer{} to your questions not yet seen", plural(unseen)));
    }
    if open > 0 {
        parts.push(format!("{open} question{} still unanswered", plural(open)));
    }
    if parts.is_empty() {
        return String::new();
    }
    let place = place.map_or_else(|| path(dir, PAGE), str::to_string);
    format!("{}: open {place}", parts.join(", "))
}

/// Whether notifying is turned on; off until it is.
pub fn read_config(dir: &str) -> bool {
    let parsed = fs::read(path(dir, CONFIG)).ok().and_then(|b| jsjson::parse(&String::from_utf8_lossy(&b)).ok());
    match parsed.as_ref().and_then(|config| config.get("notify")) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(on)) => *on,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

pub fn write_config(dir: &str, notify: bool) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(path(dir, CONFIG), jstext::to_json(&json!({ "notify": notify })))
}
