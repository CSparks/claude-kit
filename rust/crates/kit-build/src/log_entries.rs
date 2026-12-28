//! The build log read back (`kit_broker::slots::build_log`): each build, each edit, each shell command that waited and each
//! call handed to the Node runner, joined from its start and its end line, and the lines nobody can read.

use std::collections::HashMap;
use std::path::Path;
use std::{fs, io};

use kit_broker::slots::build_log::{day, MS_PER_DAY, SUFFIX};
use kit_broker::slots::iso_time::date_parse;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Build,
    Edit,
    /// A shell command that rewrites sources and waited for a build, or was refused.
    Shell,
    /// A command whose writes cannot be told, not held beside a build: one line.
    Unheld,
    /// A call the Node runner carried out: one line, and no word of how it went.
    HandedOver,
    /// A call that went there because this program was missing.
    FellBack,
}

#[derive(Debug)]
pub struct Entry {
    pub kind: Kind,
    /// `None` for an edit that never waited, and for a start in a file not read.
    pub start: Option<Value>,
    pub end: Option<Value>,
    /// When it was asked for, and the last word of it.
    pub at_ms: i64,
    pub last_ms: i64,
}

impl Entry {
    /// What its end line says under `key`, else its start line; null for neither.
    pub fn get(&self, key: &str) -> &Value {
        let of = |line: &'_ Option<Value>| line.as_ref().and_then(|line| line.get(key)).is_some();
        let line = if of(&self.end) { &self.end } else { &self.start };
        line.as_ref().and_then(|line| line.get(key)).unwrap_or(&Value::Null)
    }

    pub fn text(&self, key: &str) -> &str {
        self.get(key).as_str().unwrap_or("")
    }

    /// Whether nothing was written of its end though something was due.
    pub fn is_open(&self) -> bool {
        matches!(self.kind, Kind::Build | Kind::Edit | Kind::Shell) && self.end.is_none()
    }
}

/// A line of the log that gave no entry.
#[derive(Debug)]
pub struct Unread {
    pub file: String,
    pub line: usize,
    pub why: String,
}

#[derive(Debug, Default)]
pub struct Entries {
    /// In the order they were asked for.
    pub all: Vec<Entry>,
    pub unread: Vec<Unread>,
}

/// One line, before it finds its other half.
struct Line {
    kind: Kind,
    id: String,
    is_end: bool,
    at_ms: i64,
    said_ms: i64,
}

fn time(record: &Value, key: &str) -> Option<i64> {
    date_parse(record.get(key)?.as_str()?)
}

fn read_line(record: &Value) -> Result<Line, String> {
    let of = |key: &str| record.get(key).and_then(Value::as_str).unwrap_or("");
    let (kind, is_end) = match (of("kind"), of("event")) {
        ("build", "start") => (Kind::Build, false),
        ("build", "end") => (Kind::Build, true),
        ("build", "handed-over") => (Kind::HandedOver, false),
        ("build", "fell-back") => (Kind::FellBack, false),
        ("edit", "start") => (Kind::Edit, false),
        ("edit", "end") => (Kind::Edit, true),
        ("shell", "start") => (Kind::Shell, false),
        ("shell", "end") => (Kind::Shell, true),
        ("shell", "unheld") => (Kind::Unheld, false),
        (kind, event) => return Err(format!("kind `{kind}` with event `{event}` is not known")),
    };
    if of("id").is_empty() {
        return Err("no id".to_string());
    }
    let (asked, said) = match kind {
        Kind::Edit | Kind::Shell | Kind::Unheld => (time(record, "start"), time(record, "end")),
        _ => (time(record, "asked"), time(record, "ts")),
    };
    let at_ms = asked.or(said).ok_or("no time")?;
    Ok(Line { kind, id: of("id").to_string(), is_end, at_ms, said_ms: said.unwrap_or(at_ms) })
}

impl Entries {
    fn add(&mut self, places: &mut HashMap<(Kind, String), usize>, line: Line, record: Value) {
        let at = *places.entry((line.kind, line.id)).or_insert(self.all.len());
        if at == self.all.len() {
            self.all.push(Entry { kind: line.kind, start: None, end: None, at_ms: line.at_ms, last_ms: line.said_ms });
        }
        let entry = &mut self.all[at];
        entry.at_ms = entry.at_ms.min(line.at_ms);
        entry.last_ms = entry.last_ms.max(line.said_ms);
        *(if line.is_end { &mut entry.end } else { &mut entry.start }) = Some(record);
    }

    /// Everything of the log in `dir` whose last word is `since_ms` or later. A folder that is not there is an empty log.
    pub fn read(dir: &str, since_ms: i64) -> io::Result<Entries> {
        // The start of what ended in the span may lie a day before it.
        let oldest = format!("{}{SUFFIX}", day(since_ms - MS_PER_DAY));
        let mut names = Vec::new();
        match fs::read_dir(dir) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            files => {
                for file in files? {
                    names.push(file?.file_name().to_string_lossy().into_owned());
                }
            }
        }
        names.retain(|name| name.ends_with(SUFFIX) && *name >= oldest);
        names.sort();
        let (mut entries, mut places) = (Entries::default(), HashMap::new());
        for file in names {
            let bytes = fs::read(Path::new(dir).join(&file))?;
            for (at, line) in String::from_utf8_lossy(&bytes).lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
                let read = serde_json::from_str::<Value>(line).map_err(|error| format!("not JSON: {error}")).and_then(|record| Ok((read_line(&record)?, record)));
                match read {
                    Ok((line, record)) => entries.add(&mut places, line, record),
                    Err(why) => entries.unread.push(Unread { file: file.clone(), line: at + 1, why }),
                }
            }
        }
        entries.all.retain(|entry| entry.last_ms >= since_ms);
        entries.all.sort_by_key(|entry| entry.at_ms);
        Ok(entries)
    }
}
