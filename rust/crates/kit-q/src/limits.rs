//! The time a search may take, so it ends with a message instead of hanging (scripts/q-time-limit.mjs).

use std::time::{Duration, Instant};

use kit_base::Env;
use kit_store::js::number;

use crate::row::Row;
use crate::text::seconds;

const QUERY_BUDGET_MS: f64 = 60_000.0;
const BUDGET_ENV: &str = "CLAUDE_KIT_Q_BUDGET_MS";

pub fn budget_ms(env: &Env) -> f64 {
    let set = env.non_empty(BUDGET_ENV).map(number).filter(|ms| ms.is_finite() && *ms >= 0.0);
    set.unwrap_or(QUERY_BUDGET_MS)
}

/// When a search that starts now has to end.
pub fn deadline(env: &Env) -> Instant {
    Instant::now() + Duration::from_secs_f64(budget_ms(env) / 1000.0)
}

/// The row of a search cut short. `at` is the file whose text the pattern was still matching: there the pattern is the cost.
pub fn stopped_row(env: &Env, read: usize, total: usize, at: Option<&str>) -> Row {
    let at = at.map_or_else(String::new, |file| format!(" (still matching in {file})"));
    Row::stopped(format!(
        "STOPPED at the {} query limit after {read} of {total} candidate files{at}: the hits below are partial and a missing hit proves nothing; \
         narrow with --path, --lang or a longer literal, and never nest repeats such as (x.*\\n)* : with -U a . also matches a newline",
        seconds(budget_ms(env))
    ))
}

/// The row of a search whose pattern went through too many tries in one file.
pub fn too_costly_row(read: usize, total: usize, at: &str) -> Row {
    Row::stopped(format!(
        "STOPPED after {read} of {total} candidate files: the pattern takes too many steps in {at}, so the hits below are partial and a missing hit \
         proves nothing; narrow with --path, drop a look-around or back-reference, and never nest repeats such as (x.*\\n)*"
    ))
}

/// The row of an answer from an index another run was writing.
pub fn busy_row(database: &str) -> Row {
    Row::stopped(format!(
        "NOTE: the index {database} is being written by another q (the resident server or another session), so this answer comes from it as \
         last refreshed: edits since then may be missing and a missing hit proves nothing"
    ))
}
