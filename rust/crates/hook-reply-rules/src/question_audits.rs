//! The machine-local record of audited questionnaires (hooks/lib/question-audits.mjs), one JSON line per call in
//! `<claude home>/claude-kit-state/question-audits.jsonl`.

use std::collections::HashSet;

use kit_base::Env;

/// Thin summaries of one session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misses {
    pub session: String,
    pub count: u64,
}

/// Appends one line; an empty `parts` records a sound summary. Best effort.
pub fn record_audit(_env: &Env, _now_ms: i64, _session: &str, _project: &str, _call: Option<&str>, _parts: &[String]) {
    todo!()
}

/// Every recorded call id.
pub fn audited_calls(_env: &Env) -> HashSet<String> {
    todo!()
}

/// Thin summaries per session in the last `days`, most first.
pub fn misses_since(_env: &Env, _project: &str, _days: i64, _now_ms: i64) -> Vec<Misses> {
    todo!()
}
