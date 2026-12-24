//! The machine-local record of how strict each gate is: every hook block, and the verdict on whether the work it
//! stopped was reasonable (hooks/lib/gate-strictness.mjs).

use kit_base::Env;
use serde_json::Value;

/// Stopped-reasonable-work verdicts before a check is a loosen candidate.
pub const LOOSEN_MIN_STOPS: u64 = 3;

/// One hook block; an empty `agent` is the main thread.
#[derive(Clone, Copy, Debug, Default)]
pub struct Block<'a> {
    pub session: &'a str,
    pub agent: &'a str,
    pub check: &'a str,
    pub project: &'a str,
    pub line: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub check: String,
    pub blocks: u64,
    pub captures: u64,
    pub stopped: u64,
    pub fair: u64,
    pub examples: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub checks: Vec<Row>,
    pub candidates: Vec<Row>,
    pub min_stops: u64,
}

/// Every recorded block and verdict.
pub fn read_events(_env: &Env) -> Vec<Value> {
    todo!()
}

/// Appends one block; nothing is recorded without a check and a session, or in a gate dry run.
pub fn record_block(_env: &Env, _block: &Block, _now_ms: i64) {
    todo!()
}

pub fn record_verdict(_env: &Env, _check: &str, _stopped: bool, _note: &str, _session: &str, _now_ms: i64) {
    todo!()
}

/// `filings` are `kit_store::questions::process_failure_filings::filing_entries`.
pub fn strictness_report(_events: &[Value], _filings: &[Value], _min_stops: u64) -> Report {
    todo!()
}

pub fn report_lines(_report: &Report) -> Vec<String> {
    todo!()
}
