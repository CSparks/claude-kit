//! What the broker did while nobody was looking, as banner lines for orient (scripts/broker/summary.mjs).

use std::fs;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::stat_cache::mtime_ms;
use kit_base::Env;
use kit_store::questions::bill_of_work::AWAITING_BILL;
use serde_json::Value;

use crate::config::{broker_paths, lane_configs, read_broker_config, BrokerConfig};
use crate::js_value;
use crate::lock::{pid_alive, read_lock};
use crate::result::list_queue;
use crate::slots::iso_time::date_parse;

use super::control::is_paused;
use super::deferred::deferred_lines;
use super::live_patch::live_line;
use super::metrics::rollup_line;
use super::preimage::read_inflight;
use super::queue_age::{age_minutes, oldest_queued_ms};

const MAX_LANDS: usize = 10;
const MAX_DEFERRED: usize = 4;
const DEFERRED_LINE_MAX: usize = 200;
const SHA_CHARS: usize = 8;
const MS_PER_MIN: f64 = 60_000.0;

fn text_of(value: Option<&Value>) -> String {
    value.map_or_else(|| "undefined".to_string(), js_value::string)
}

fn exists(path: &str) -> bool {
    std::path::Path::new(path).exists()
}

/// The lock record of the live daemon holding this lane.
fn holder(cfg: &BrokerConfig) -> Option<Value> {
    let held = read_lock(&broker_paths(cfg).lock).filter(|h| !h.is_null())?;
    pid_alive(held.get("pid").and_then(Value::as_i64)?).then_some(held)
}

/// True while a live broker daemon holds this checkout's lock.
pub fn broker_live(cfg: &BrokerConfig) -> bool {
    holder(cfg).is_some()
}

fn lane_no_daemon(cfg: &BrokerConfig, root: &str, kit_root: &str, now_ms: i64) -> Vec<String> {
    if !exists(&broker_paths(cfg).home) || broker_live(cfg) || is_paused(cfg) {
        return Vec::new();
    }
    let queued = list_queue(cfg).len();
    if queued == 0 {
        return Vec::new();
    }
    let oldest = age_minutes(oldest_queued_ms(cfg, now_ms).unwrap_or(0.0));
    let script = jspath::slashed(&jspath::join(Style::native(), &[kit_root, "scripts", "broker", "broker.mjs"]));
    let lane = cfg.lane.as_deref().filter(|l| !l.is_empty());
    let shown = lane.map(|l| if plain_name(l) { l } else { "oddly named" });
    let in_queue = shown.map_or_else(String::new, |l| format!(" in the {l} queue"));
    vec![
        format!("--- OPEN, {AWAITING_BILL}: {queued} broker job(s) queued{in_queue}, no daemon running (oldest waiting {oldest} min) ---"),
        start_line(&script, &jspath::slashed(root), lane),
        String::new(),
    ]
}

/// Orient's OPEN block when jobs wait and no daemon is alive, empty otherwise or when the queue is paused.
pub fn no_daemon_block(root: &str, kit_root: &str, now_ms: i64, env: &Env) -> Result<Vec<String>, String> {
    let cfg = read_broker_config(root, None, env)?;
    Ok(lane_configs(&cfg).iter().flat_map(|lane| lane_no_daemon(lane, root, kit_root, now_ms)).collect())
}

fn head_units(text: &str, units: usize) -> String {
    let taken: Vec<u16> = text.encode_utf16().take(units).collect();
    String::from_utf16_lossy(&taken)
}

fn modified_ms(path: &str) -> Option<f64> {
    fs::metadata(path).ok().map(|meta| mtime_ms(&meta))
}

/// The landed results newer than the last look, oldest first. A result not modified since cannot have landed since.
fn landed_since(results: &str, since: f64) -> Vec<Value> {
    let Ok(entries) = fs::read_dir(results) else { return Vec::new() };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".json")).collect();
    names.sort_by(|a, b| jstext::cmp_utf16(a, b));
    let finished = |r: &Value| r.get("finishedAt").and_then(Value::as_str).and_then(date_parse);
    let mut landed: Vec<Value> = names
        .iter()
        .map(|name| jspath::join(Style::native(), &[results, name]))
        .filter(|file| modified_ms(file).is_some_and(|m| m > since))
        .filter_map(|file| serde_json::from_str::<Value>(&String::from_utf8_lossy(&fs::read(file).ok()?)).ok())
        .filter(|r| r.get("status").and_then(Value::as_str) == Some("landed") && finished(r).is_some_and(|at| at as f64 > since))
        .collect();
    landed.sort_by_key(finished);
    landed
}

fn stamp(seen: &str, now_ms: i64) {
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(u64::try_from(now_ms).unwrap_or(0));
    let mut options = fs::OpenOptions::new();
    options.write(true);
    // Only the time of a regular file changes: nothing is emptied and no link is followed (`differences.json`).
    match fs::symlink_metadata(seen) {
        Ok(meta) if meta.is_file() => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            options.create_new(true);
        }
        _ => return,
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(OPEN_REPARSE_POINT);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let _ = options.open(seen).and_then(|file| file.set_modified(at));
}

/// A lane name that can stand in a command line as it is.
fn plain_name(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A path that means itself between double quotes in every shell: letters, digits, space and `/ \ : . _ - ( )`.
fn quotable(path: &str) -> bool {
    path.chars().all(|c| c.is_alphanumeric() || " /\\:._-()".contains(c))
}

/// The line that starts a lane's daemon, or why none is shown. Text from the config or a path never reaches a shell line
/// unchecked (`differences.json`).
fn start_line(script: &str, root: &str, lane: Option<&str>) -> String {
    let unsafe_part = if lane.is_some_and(|l| !plain_name(l)) {
        "the lane's name"
    } else if !quotable(root) {
        "the path of this checkout"
    } else if !quotable(script) {
        "the path of the kit's broker script"
    } else {
        let flag = lane.map_or_else(String::new, |l| format!(" --lane {l}"));
        return format!("  tell the maintainer; if he signs it, start one: node \"{script}\" --root \"{root}\"{flag} --log auto   (any submit or wait also starts one)");
    };
    format!("  tell the maintainer; no start command is shown, because {unsafe_part} holds characters that are not safe to paste")
}

/// The banner lines of a checkout that has run a broker, and the stamp of this look. `Err` where the JavaScript throws.
pub fn broker_lines(root: &str, now_ms: i64, env: &Env) -> Result<Vec<String>, String> {
    let cfg = read_broker_config(root, None, env)?;
    let paths = broker_paths(&cfg);
    if !exists(&paths.home) {
        return Ok(Vec::new());
    }
    let live = holder(&cfg);
    let origin = live.as_ref().filter(|h| js_value::truthy(h.get("spawnedBy"))).map_or_else(String::new, |h| {
        let ts = h.get("ts").filter(|t| js_value::truthy(Some(t))).map_or_else(|| "?".to_string(), js_value::string);
        let log = h.get("log").filter(|l| js_value::truthy(Some(l))).map_or_else(String::new, |l| format!("; log {}", js_value::string(l)));
        format!(" (started {ts} by {}{log})", text_of(h.get("spawnedBy")))
    });
    let state = if live.is_some() { "daemon live" } else { "daemon not running" };
    let paused = if is_paused(&cfg) { ", PAUSED" } else { "" };
    let mut lines = vec![format!("broker: {state}{origin}{paused}")];
    lines.extend(rollup_line(&cfg, now_ms));
    lines.push(format!("  {}", live_line(&cfg)));
    if let Some(inflight) = read_inflight(&cfg).filter(|i| js_value::truthy(Some(i))) {
        let started = inflight.get("startedAt").and_then(Value::as_str).and_then(date_parse);
        let minutes = started.map_or_else(|| "NaN".to_string(), |at| jstext::number_text(((now_ms - at) as f64 / MS_PER_MIN + 0.5).floor()));
        lines.push(format!("  in flight: {} ({minutes} min, tree holds its changes until it restores)", text_of(inflight.get("id"))));
    }
    let deferred = deferred_lines(&cfg, env)?;
    for line in deferred.iter().take(MAX_DEFERRED) {
        if line.encode_utf16().count() > DEFERRED_LINE_MAX {
            lines.push(format!("  {}…", head_units(line, DEFERRED_LINE_MAX - 1)));
        } else {
            lines.push(format!("  {line}"));
        }
    }
    if deferred.len() > MAX_DEFERRED {
        let file = jspath::join(Style::native(), &[&paths.home, "deferred.json"]);
        lines.push(format!("  +{} more deferred — {file}", deferred.len() - MAX_DEFERRED));
    }
    let seen = jspath::join(Style::native(), &[&paths.home, "last-seen"]);
    let landed = landed_since(&paths.results, modified_ms(&seen).unwrap_or(0.0));
    for r in &landed[landed.len().saturating_sub(MAX_LANDS)..] {
        let sha = r.get("landed").filter(|l| !l.is_null()).ok_or("a landed result names no landing")?;
        let ticket = r.get("ticket").filter(|t| js_value::truthy(Some(t))).map(js_value::string).unwrap_or_default();
        lines.push(format!("  landed {} {ticket} ({})", head_units(&text_of(sha.get("sha")), SHA_CHARS), text_of(r.get("id"))));
    }
    stamp(&seen, now_ms);
    Ok(lines)
}

#[cfg(test)]
#[path = "summary_tests.rs"]
mod tests;
