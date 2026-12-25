//! The tickets of checks that judged nothing: one per hook and cause, however often it fails. In memory; it starts nothing.

use std::collections::HashMap;

use hook_core::budget::EXCESS;
use hook_core::check::script_of;
use hook_core::runs::{Failure, FailureCause};
use serde_json::{json, Value};

pub type Key = (&'static str, FailureCause);

/// The failures filed, each with the time from which it is filed again.
#[derive(Default)]
pub struct Failures {
    again_ms: HashMap<Key, i64>,
}

impl Failures {
    /// Those of `failures` with no ticket yet. Each counts as filed from here on.
    pub fn unfiled<'a>(&mut self, failures: &'a [Failure], now_ms: i64) -> Vec<&'a Failure> {
        let mut found = Vec::new();
        for one in failures {
            let again_ms = self.again_ms.entry((one.hook, one.cause)).or_insert(now_ms);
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
    let script = script_of(failure.hook);
    let (cause, what) = match failure.cause {
        FailureCause::TimeLimit => ("time-limit", "passed its time limit"),
        FailureCause::Crash => ("crash", "crashed"),
        FailureCause::FailedOpen => ("failed-open", "failed open"),
    };
    json!({ "shape": format!("hook-error:{script}:{cause}"), "title": format!("hook {script} {what}"), "detail": failure.detail, "project": project })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(hook: &'static str, cause: FailureCause) -> Failure {
        Failure { hook, cause, detail: "why".into() }
    }

    #[test]
    fn a_hook_has_one_ticket_for_each_cause_until_its_time_is_over() {
        let mut failures = Failures::default();
        let all = [failed("lint", FailureCause::Crash), failed("lint", FailureCause::TimeLimit), failed("jscpd", FailureCause::Crash)];
        assert_eq!(failures.unfiled(&all, 0).len(), all.len());
        assert!((1..1000).all(|at| failures.unfiled(&all, at).is_empty()));
        assert_eq!(failures.unfiled(&all, EXCESS.reviewed_ms).len(), all.len());
        let shapes: Vec<Value> = all.iter().map(|one| ticket(one, "repo")["shape"].clone()).collect();
        assert_eq!(shapes, ["hook-error:lint.mjs:crash", "hook-error:lint.mjs:time-limit", "hook-error:jscpd.mjs:crash"]);
    }

    #[test]
    fn a_ticket_that_was_not_filed_is_tried_again_later() {
        let mut failures = Failures::default();
        let one = [failed("lint", FailureCause::Crash)];
        failures.unfiled(&one, 0);
        failures.lost(("lint", FailureCause::Crash), 0);
        assert!(failures.unfiled(&one, 1).is_empty());
        assert_eq!(failures.unfiled(&one, EXCESS.joins_ms).len(), 1);
    }
}
