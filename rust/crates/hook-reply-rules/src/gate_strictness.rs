//! The machine-local record of how strict each gate is: every hook block, and the verdict on whether the work it
//! stopped was reasonable (hooks/lib/gate-strictness.mjs).

use std::collections::HashMap;

use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::questions::reap_state::state_dir;
use kit_store::tickets::js_text::locale_compare;
use serde_json::{Map, Value};

use crate::js::{first_units, squash};
use crate::question_audits::{append_line, read_lines};

/// Stopped-reasonable-work verdicts before a check is a loosen candidate.
pub const LOOSEN_MIN_STOPS: u64 = 3;
const FILE: &str = "gate-strictness.jsonl";
const MAX_LINES: usize = 5000;
const EXAMPLES_SHOWN: usize = 3;
const NOTE_MAX: usize = 200;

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

fn path(env: &Env) -> Option<String> {
    state_dir(env).ok().map(|dir| jspath::join(Style::native(), &[&dir, FILE]))
}

fn clip(text: &str) -> String {
    first_units(&squash(text), NOTE_MAX)
}

/// Every recorded block and verdict.
pub fn read_events(env: &Env) -> Vec<Value> {
    read_lines(path(env).as_deref())
}

fn append(env: &Env, fields: Vec<(&str, Value)>) {
    if is_gate_dry_run(env) {
        return;
    }
    let Some(file) = path(env) else {
        return;
    };
    let entry: Map<String, Value> = fields.into_iter().map(|(key, value)| (key.to_string(), value)).collect();
    append_line(&file, &Value::Object(entry), MAX_LINES);
}

/// Appends one block; nothing is recorded without a check and a session, or in a gate dry run.
pub fn record_block(env: &Env, block: &Block, now_ms: i64) {
    if block.check.is_empty() || block.session.is_empty() {
        return;
    }
    let mut fields = vec![("at", now_ms.into()), ("kind", "block".into()), ("session", block.session.into())];
    if !block.agent.is_empty() {
        fields.push(("agent", block.agent.into()));
    }
    fields.extend([("check", block.check.into()), ("project", block.project.into()), ("line", clip(block.line).into())]);
    append(env, fields);
}

pub fn record_verdict(env: &Env, check: &str, stopped: bool, note: &str, session: &str, now_ms: i64) {
    if check.is_empty() {
        return;
    }
    let fields = vec![
        ("at", now_ms.into()),
        ("kind", "verdict".into()),
        ("session", session.into()),
        ("check", check.into()),
        ("stopped", stopped.into()),
        ("note", clip(note).into()),
    ];
    append(env, fields);
}

#[derive(Default)]
struct Rows {
    list: Vec<Row>,
    at: HashMap<String, usize>,
}

impl Rows {
    fn row(&mut self, check: &str) -> &mut Row {
        let slot = *self.at.entry(check.to_string()).or_insert_with(|| {
            self.list.push(Row { check: check.to_string(), ..Row::default() });
            self.list.len() - 1
        });
        &mut self.list[slot]
    }
}

/// `filings` are `kit_store::questions::process_failure_filings::filing_entries`.
pub fn strictness_report(events: &[Value], filings: &[Value], min_stops: u64) -> Report {
    let mut rows = Rows::default();
    let text = |e: &Value, key: &str| e.get(key).and_then(Value::as_str).map(str::to_string);
    for event in events {
        let Some(check) = text(event, "check") else {
            continue;
        };
        let kind = text(event, "kind");
        if kind.as_deref() == Some("block") {
            rows.row(&check).blocks += 1;
        }
        if kind.as_deref() != Some("verdict") {
            continue;
        }
        let row = rows.row(&check);
        if event.get("stopped") != Some(&Value::Bool(true)) {
            row.fair += 1;
            continue;
        }
        row.stopped += 1;
        if let Some(note) = text(event, "note").filter(|n| !n.is_empty() && row.examples.len() < EXAMPLES_SHOWN) {
            row.examples.push(note);
        }
    }
    for gate in filings.iter().filter_map(|f| text(f, "gate")) {
        rows.row(&gate).captures += 1;
    }
    let mut checks = rows.list;
    checks.sort_by(|a, b| b.stopped.cmp(&a.stopped).then(b.blocks.cmp(&a.blocks)).then_with(|| locale_compare(&a.check, &b.check)));
    let candidates = checks.iter().filter(|c| c.stopped >= min_stops).cloned().collect();
    Report { checks, candidates, min_stops }
}

pub fn report_lines(report: &Report) -> Vec<String> {
    if report.checks.is_empty() {
        return vec!["No gate blocks recorded yet.".to_string()];
    }
    let min = report.min_stops;
    let mut lines = vec![if report.candidates.is_empty() {
        format!("No check has {min} or more blocks that stopped reasonable work.")
    } else {
        format!("Loosen candidates ({min}+ blocks that stopped reasonable work; loosening goes to the maintainer first):")
    }];
    for c in &report.candidates {
        lines.push(format!(
            "  {}: {} stopped reasonable work, {} fair, {} blocks, {} process-failure captures",
            c.check, c.stopped, c.fair, c.blocks, c.captures
        ));
        lines.extend(c.examples.iter().map(|note| format!("    e.g. {note}")));
    }
    lines.push("All checks (stopped reasonable work / fair / blocks / captures):".to_string());
    lines.extend(report.checks.iter().map(|c| format!("  {}: {} / {} / {} / {}", c.check, c.stopped, c.fair, c.blocks, c.captures)));
    lines
}
