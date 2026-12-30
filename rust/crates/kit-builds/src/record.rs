//! The record of a run, `target/broker/runs/<id>.json` of the checkout it started in: what it runs, whether it still does
//! and how it ended. The process that runs the command writes it, everyone else reads it.

use std::thread;
use std::time::{Duration, Instant};

use kit_base::jspath::{self, Style};
use kit_base::{jstext, paths, whole_write, Env};
use kit_broker::builds::detached_run::{locate_run, read_run, runs_dir};
use kit_broker::js_value;
use kit_broker::slots::iso_time::date_parse;
use serde_json::{Map, Value};

pub const RUNNING: &str = "running";
const LOOK_EVERY: Duration = Duration::from_millis(250);

pub fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

pub fn path_of(root: &str, id: &str) -> String {
    join(&[&runs_dir(root), &format!("{id}.json")])
}

/// The folder where a run's builds say whether they wait for cores.
pub fn waiting_dir(record: &Record) -> String {
    format!("{}.waiting", path_of(record.text("root"), record.text("id")))
}

pub fn checkout_of(cwd: &str, env: &Env) -> String {
    let root = paths::git_root(cwd, env);
    if root.is_empty() { cwd.to_string() } else { root }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record(pub Map<String, Value>);

impl Record {
    pub fn text(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or("")
    }

    /// A field as it reads in a sentence; empty when it is absent or zero.
    pub fn shown(&self, key: &str) -> String {
        self.0.get(key).filter(|value| js_value::truthy(Some(value))).map_or_else(String::new, js_value::string)
    }

    pub fn whole(&self, key: &str) -> i64 {
        self.0.get(key).and_then(Value::as_f64).map_or(0, |number| number as i64)
    }

    pub fn time(&self, key: &str) -> i64 {
        date_parse(self.text(key)).unwrap_or(0)
    }

    pub fn is_running(&self) -> bool {
        self.text("status") == RUNNING
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.0.insert(key.to_string(), value.into());
    }

    fn of(value: Value) -> Option<Record> {
        match value {
            Value::Object(fields) => Some(Record(fields)),
            _ => None,
        }
    }

    pub fn read(root: &str, id: &str) -> Option<Record> {
        Record::of(read_run(root, id)?)
    }

    /// Replaces the record whole, so a reader sees the old one or the new one.
    pub fn write(&self, path: &str) -> std::io::Result<()> {
        let text = jstext::to_json(&Value::Object(self.0.clone()));
        whole_write::write(path, &text).or_else(|_| std::fs::write(path, &text))
    }
}

/// The record of run `id`: of the caller's checkout, else of one above it or a submodule. Without one, the folders looked in.
pub fn locate(cwd: &str, id: &str, env: &Env) -> Result<Record, Vec<String>> {
    if let Some(own) = Record::read(&checkout_of(cwd, env), id) {
        return Ok(own);
    }
    let (found, roots) = locate_run(cwd, id, env);
    found.and_then(Record::of).ok_or(roots)
}

/// Waits until the run has ended, `cap` at most, and gives its record; `None` when there is none to read.
pub fn wait(root: &str, id: &str, cap: Duration) -> Option<Record> {
    let began = Instant::now();
    loop {
        let record = Record::read(root, id);
        let is_unreadable = record.is_none() && std::path::Path::new(&path_of(root, id)).exists();
        let goes_on = is_unreadable || record.as_ref().is_some_and(Record::is_running);
        if !goes_on || began.elapsed() >= cap {
            return record;
        }
        thread::sleep(LOOK_EVERY.min(cap.saturating_sub(began.elapsed())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn a_wait_goes_on_over_a_torn_record_and_ends_at_once_without_one() {
        let folder = Folder::new("wait");
        let path = path_of(&folder.0, "run-torn");
        std::fs::create_dir_all(runs_dir(&folder.0)).unwrap();
        std::fs::write(&path, "{\"id\":\"run-torn\",\"comm").unwrap();
        thread::scope(|scope| {
            let waited = scope.spawn(|| wait(&folder.0, "run-torn", Duration::from_secs(20)));
            thread::sleep(LOOK_EVERY * 2);
            let mut ended = Record::default();
            ended.set("status", "ended");
            ended.write(&path).unwrap();
            assert_eq!(waited.join().unwrap(), Some(ended));
        });
        assert_eq!(std::fs::read_dir(runs_dir(&folder.0)).unwrap().count(), 1, "no staging file is left");
        std::fs::write(&path, "{").unwrap();
        assert_eq!(wait(&folder.0, "run-torn", Duration::from_millis(300)), None);
        let began = Instant::now();
        assert_eq!(wait(&folder.0, "run-none", Duration::from_secs(20)), None);
        assert!(began.elapsed() < Duration::from_secs(5));
    }
}
