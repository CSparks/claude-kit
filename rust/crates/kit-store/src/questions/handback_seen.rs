//! Did a worker see a run's result, or is it still working (hooks/lib/handback-seen.mjs)? A worker resumed by SendMessage
//! that keeps starting runs and reading them has no unread runs.

use std::fs;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::Value;

use crate::subagent_transcript::{claude_home, is_live, transcript_paths};

/// `String(value || "")`.
fn text_or_empty(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(other) => other.to_string(),
    }
}

fn after(a: &str, b: &str) -> bool {
    jstext::cmp_utf16(a, b).is_gt()
}

/// True when the roster row says the agent was resumed after its last end and its transcript was written lately.
pub fn resumed_and_live(row: &Value, now_ms: i64, env: &Env) -> bool {
    let resumed = text_or_empty(row.get("resumedAt"));
    let ended = row.get("ts").map_or_else(|| "undefined".to_string(), |ts| ts.as_str().map_or_else(|| ts.to_string(), str::to_string));
    !resumed.is_empty() && after(&resumed, &ended) && is_live(row, now_ms, &claude_home(env))
}

fn run_record(dir: &str, id: &str) -> Option<Value> {
    let path = jspath::join(Style::native(), &[dir, "runs", &format!("{id}.json")]);
    serde_json::from_str(&String::from_utf8_lossy(&fs::read(path).ok()?)).ok()
}

fn started_at(dir: &str, job: &Value) -> String {
    let submitted = text_or_empty(job.get("submittedAt"));
    if !submitted.is_empty() {
        return submitted;
    }
    let id = text_or_empty(job.get("id"));
    text_or_empty(run_record(dir, &id).as_ref().and_then(|record| record.get("startedAt")))
}

fn base_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or("")
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// True when the line holds `needle` as a whole name, so run `j-1-a` is not read out of `j-1-ab`. A JSON `\n`, `\r` or `\t`
/// before it ends the word ahead.
fn names(line: &str, needle: &str) -> bool {
    line.match_indices(needle).any(|(at, _)| {
        let ahead = &line[..at];
        let starts = match ahead.chars().next_back() {
            Some('n' | 'r' | 't') => ahead[..ahead.len() - 1].ends_with('\\'),
            last => !last.is_some_and(name_char),
        };
        starts && !line[at + needle.len()..].chars().next().is_some_and(name_char)
    })
}

fn transcript_mentions(row: &Value, needles: &[&str], since: &str, env: &Env) -> bool {
    transcript_paths(row, &claude_home(env)).iter().any(|path| {
        let Ok(bytes) = fs::read(path) else { return false };
        String::from_utf8_lossy(&bytes).split('\n').any(|line| {
            needles.iter().any(|needle| names(line, needle))
                && serde_json::from_str::<Value>(line).is_ok_and(|entry| after(&text_or_empty(entry.get("timestamp")), since))
        })
    })
}

/// True when the agent started another run after `job` finished, or its transcript names the run id or its output file in an
/// entry written after it finished. `job` is `{ id, fin: { ts } }`; `jobs` is every job of the agent.
pub fn seen_by_agent(dir: &str, row: &Value, job: &Value, jobs: &[Value], env: &Env) -> bool {
    let since = text_or_empty(job.pointer("/fin/ts"));
    let id = job.get("id");
    if jobs.iter().any(|other| other.get("id") != id && after(&started_at(dir, other), &since)) {
        return true;
    }
    let id = text_or_empty(id);
    let record = run_record(dir, &id);
    let out = text_or_empty(record.as_ref().and_then(|r| r.get("out")));
    let mut needles = vec![id.as_str()];
    if !base_name(&out).is_empty() {
        needles.push(base_name(&out));
    }
    transcript_mentions(row, &needles, &since, env)
}
