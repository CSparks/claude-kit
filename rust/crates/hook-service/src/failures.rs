//! The tickets of checks that judged nothing: one per check and cause, however often it fails. In memory; it starts nothing.
//!
//! A kit ticket is public, so it names the check and the place in the source alone. What the check said, which may quote a
//! command or a file, is kept in a file of the service's own folder.

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;

use hook_core::budget::EXCESS;
use hook_core::check::script_of;
use hook_core::runs::{Failure, FailureCause};
use kit_base::iso_time::iso_string;
use kit_base::jstext;
use serde_json::{json, Value};

/// The file of [`keep`], beside the lease.
pub const LOG: &str = "failures.jsonl";

pub type Key = (&'static str, String, FailureCause);

pub fn key(failure: &Failure) -> Key {
    (failure.hook, failure.check.clone(), failure.cause)
}

/// The failures filed, each with the time from which it is filed again.
#[derive(Default)]
pub struct Failures {
    again_ms: HashMap<Key, i64>,
}

impl Failures {
    /// Those of `failures` with no ticket yet. Each counts as filed from here on.
    pub fn unfiled(&mut self, failures: Vec<Failure>, now_ms: i64) -> Vec<Failure> {
        let mut found = Vec::new();
        for one in failures {
            let again_ms = self.again_ms.entry(key(&one)).or_insert(now_ms);
            if *again_ms <= now_ms {
                *again_ms = now_ms + EXCESS.reviewed_ms;
                found.push(one);
            }
        }
        found
    }

    /// Nothing could be filed: the next failure tries once more, though not at once.
    pub fn lost(&mut self, key: Key, now_ms: i64) {
        self.again_ms.insert(key, now_ms + EXCESS.joins_ms);
    }
}

/// The arguments of the kit's filer; one `shape` has one open ticket.
pub fn ticket(failure: &Failure, project: &str) -> Value {
    let Failure { hook, check, cause, place, .. } = failure;
    let script = script_of(hook);
    let (shape, title) = match cause {
        FailureCause::TimeLimit => (format!("hook-error:{script}:time-limit"), format!("hook {script} passed its time limit")),
        FailureCause::Crash => (format!("hook-error:{script}:crash"), format!("hook {script} crashed")),
        FailureCause::FailedOpen => (format!("hook-error:{script}:failed-open"), format!("hook {script} failed open")),
        FailureCause::Fault => (format!("gate-check-error:{hook}:{check}"), format!("{hook} check {check} threw and was skipped")),
    };
    let at = if place.is_empty() { String::new() } else { format!(" at {place}") };
    let detail = format!("{title}{at}. What it said may quote a command, so it is not in this public ticket: see {LOG} in the hook service's folder on that machine.");
    json!({ "shape": shape, "title": title, "detail": detail, "project": project })
}

/// Appends what a filed failure said to `file`. A line that cannot be written is lost: its ticket stands.
pub fn keep(file: &str, failure: &Failure, now_ms: i64) {
    let line = json!({ "at": iso_string(now_ms), "shape": ticket(failure, "")["shape"], "place": failure.place, "said": failure.detail });
    let _ = OpenOptions::new().create(true).append(true).open(file).and_then(|mut file| writeln!(file, "{}", jstext::to_json(&line)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(hook: &'static str, cause: FailureCause) -> Failure {
        Failure { hook, check: "whole".into(), cause, place: "x/src/lib.rs:7".into(), detail: "a-secret".into() }
    }

    #[test]
    fn a_hook_has_one_ticket_for_each_cause_until_its_time_is_over() {
        let mut failures = Failures::default();
        let all = || vec![failed("flush", FailureCause::Crash), failed("flush", FailureCause::TimeLimit), failed("flush", FailureCause::Fault), failed("pre-write", FailureCause::Crash)];
        assert_eq!(failures.unfiled(all(), 0), all());
        assert!((1..1000).all(|at| failures.unfiled(all(), at).is_empty()));
        assert_eq!(failures.unfiled(all(), EXCESS.reviewed_ms), all());
        let tickets: Vec<Value> = all().iter().map(|one| ticket(one, "repo")).collect();
        let shapes: Vec<&Value> = tickets.iter().map(|ticket| &ticket["shape"]).collect();
        assert_eq!(shapes, ["hook-error:flush.mjs:crash", "hook-error:flush.mjs:time-limit", "gate-check-error:flush:whole", "hook-error:pre-write.mjs:crash"]);
        assert!(tickets.iter().all(|ticket| !ticket.to_string().contains("a-secret") && ticket["detail"].as_str().unwrap().contains(" at x/src/lib.rs:7")));
    }

    #[test]
    fn a_ticket_that_was_not_filed_is_tried_again_later() {
        let mut failures = Failures::default();
        let one = || vec![failed("flush", FailureCause::Crash)];
        failures.unfiled(one(), 0);
        failures.lost(key(&one()[0]), 0);
        assert!(failures.unfiled(one(), 1).is_empty());
        assert_eq!(failures.unfiled(one(), EXCESS.joins_ms).len(), 1);
    }
}
