//! `gate-strictness mark <check-id> <stopped|fair> [what it stopped]` records a verdict on a hook block, and
//! `gate-strictness report` lists the checks that repeatedly stopped reasonable work. A verdict loosens nothing.

use hook_reply_rules::gate_strictness::{read_events, record_verdict, report_lines, strictness_report, LOOSEN_MIN_STOPS};
use kit_store::command::{Answer, Call, FAILED};
use kit_store::questions::process_failure_filings::filing_entries;

use crate::said;

const USAGE: &str = "usage: gate-strictness mark <check-id> <stopped|fair> [\"<what it stopped>\"] | gate-strictness report";
const STOPPED: &str = "stopped";
const FAIR: &str = "fair";
/// A verdict belongs to no session.
const NO_SESSION: &str = "";

pub fn run(call: &Call) -> Option<Answer> {
    let words: Vec<&str> = call.args.iter().map(String::as_str).collect();
    Some(match words[..] {
        ["report", ..] => {
            let report = strictness_report(&read_events(&call.env), &filing_entries(&call.env), LOOSEN_MIN_STOPS);
            said(&report_lines(&report).join("\n"))
        }
        ["mark", check, verdict @ (STOPPED | FAIR), ref note @ ..] if !check.is_empty() => {
            let stopped = verdict == STOPPED;
            record_verdict(&call.env, check, stopped, &note.join(" "), NO_SESSION, call.now_ms);
            said(&format!("Recorded: {check} {}.", if stopped { "stopped reasonable work" } else { "was a fair block" }))
        }
        _ => Answer { code: FAILED, ..said(USAGE) },
    })
}
