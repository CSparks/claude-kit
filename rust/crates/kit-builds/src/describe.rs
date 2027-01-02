//! What a run's record tells its caller.

use kit_broker::builds::detached_run::runs_dir;
use kit_broker::finished_log::FINISHED_LOG;

use crate::limit::waiting_since;
use crate::record::{join, waiting_dir, Record};
use crate::usage::MOST_QUEUED_S;

pub const CANCELLED: &str = "cancelled";
pub const TIMEOUT: &str = "timeout";
pub const QUEUED_TIMEOUT: &str = "queued-timeout";
const TAIL_LINES: usize = 30;
const REBUILT_SHOWN: usize = 6;
const MS_PER_SECOND: i64 = 1000;

fn seconds(from_ms: i64, to_ms: i64) -> i64 {
    ((to_ms - from_ms + MS_PER_SECOND / 2).div_euclid(MS_PER_SECOND)).max(0)
}

/// The last lines of the output, empty when there is none.
fn tail(file: &str) -> String {
    let Ok(bytes) = std::fs::read(file) else { return String::new() };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_suffix('\n').map_or(&*text, |text| text.strip_suffix('\r').unwrap_or(text));
    let lines: Vec<&str> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
}

fn limit_text(record: &Record) -> String {
    let (why, waited) = (record.text("why"), record.shown("waitedS"));
    let raised = if why.is_empty() { String::new() } else { format!(", raised: {why}") };
    let queued = if waited.is_empty() { waited } else { format!(", queued {waited} s, not counted in the limit") };
    format!("limit {} s{raised}{queued}", record.shown("limitS"))
}

/// The crates cargo compiled again and why.
fn rebuilt(record: &Record) -> Option<String> {
    let dirty = record.0.get("dirty")?.as_array().filter(|dirty| !dirty.is_empty())?;
    let text = |entry: &serde_json::Value, key: &str| entry.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut crates: Vec<String> = dirty.iter().map(|entry| text(entry, "crate")).collect();
    let shown: Vec<String> = dirty.iter().take(REBUILT_SHOWN).map(|entry| format!("{} ({})", text(entry, "crate"), text(entry, "reason"))).collect();
    crates.sort();
    crates.dedup();
    let more = if dirty.len() > REBUILT_SHOWN { format!(", +{} more", dirty.len() - REBUILT_SHOWN) } else { String::new() };
    Some(format!("  cargo rebuilt {} crate{}: {}{more}", crates.len(), if crates.len() == 1 { "" } else { "s" }, shown.join(", ")))
}

fn running(record: &Record, now_ms: i64) -> String {
    let (id, started) = (record.text("id"), record.text("startedAt"));
    let since_start = seconds(record.time("startedAt"), now_ms);
    let ran = (since_start - record.whole("waitedS")).max(0);
    let mut lines = vec![format!("  still running since {}Z ({since_start} s, ran {ran} s, {})", started.get(11..19).unwrap_or(""), limit_text(record))];
    let folder = record.text("waitingFor");
    if !folder.is_empty() {
        lines.push(format!("  waiting for {folder} (not counted in the limit)"));
    } else if let Some(since) = waiting_since(&waiting_dir(record)) {
        lines.push(format!(
            "  queued for cores for {} s: it keeps its place for up to {MOST_QUEUED_S} s, after this call and your turn end too, not counted in the limit: do not send it again (`builds` shows the queue and its reason now)",
            seconds(since, now_ms)
        ));
    }
    let log = join(&[record.text("root"), "target", "broker", FINISHED_LOG]);
    lines.extend([
        format!("  output: {}", record.text("out")),
        format!("  DO NOT ASK FOR ITS RESULT: there is none until it ends, and `builds --result` or `--wait` on it now is refused. Its end is one line in {log} ({id} exit<N>|timeout|queued-timeout)."),
        "  Do not sleep or poll: finish what needs no result, then write your handoff naming this id and the output file, and end; the orchestrator resumes you from that line,".to_string(),
        format!("  and only then `builds --result {id}` reads it."),
    ]);
    lines.join("\n")
}

fn ended(record: &Record) -> String {
    let exit = record.0.get("exit").map_or_else(|| "undefined".to_string(), kit_broker::js_value::string);
    let verdict = match record.text("status") {
        CANCELLED => format!("cancelled by {}", record.text("cancelledBy")),
        TIMEOUT => format!("stopped at its {} s limit", record.shown("limitS")),
        QUEUED_TIMEOUT => format!("never started (still queued for cores when its queue wait ended): run it again (exit {exit})"),
        _ => format!("ended with exit {exit}"),
    };
    let took = seconds(record.time("startedAt"), record.time("endedAt"));
    let mut lines = vec![format!("  {verdict} after {took} s ({})", limit_text(record)), format!("  output: {}", record.text("out"))];
    lines.extend(Some(record.text("recovered")).filter(|note| !note.is_empty()).map(|note| format!("  broker: {note}")));
    lines.extend(Some(record.text("stopped")).filter(|names| !names.is_empty()).map(|names| format!("  stopped: {names}")));
    lines.extend(rebuilt(record));
    lines.push(tail(record.text("out")));
    lines.join("\n")
}

pub fn describe(record: &Record, now_ms: i64) -> String {
    let rest = if record.is_running() { running(record, now_ms) } else { ended(record) };
    format!("run {}: {}\n{rest}", record.text("id"), record.text("command"))
}

/// The answer for an id with no record in `roots`, by the option `flag` it was asked with.
pub fn missing(flag: &str, id: &str, roots: &[String]) -> String {
    let folders: Vec<String> = roots.iter().map(|root| format!("  {}", runs_dir(root))).collect();
    format!(
        "builds {flag}: no such run record {id}, looked in:\n{}\nA run is recorded under the checkout it started in: call builds {flag} from that folder (or one inside the same checkout).",
        folders.join("\n")
    )
}
