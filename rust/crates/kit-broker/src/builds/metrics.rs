//! The one rollup line orient prints (`rollupLine` of scripts/broker/metrics.mjs): the last 24 hours of a checkout's
//! result files. Only the figures that line holds are computed; the full report stays JavaScript.

use std::io::{Read, Seek, SeekFrom};
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use regex::Regex;
use serde_json::Value;

use crate::config::{broker_paths, lane_configs, with_lane, BrokerConfig};
use crate::js_value;
use crate::path_relative::relative;
use crate::slots::iso_time::date_parse;

use super::stats::{load_results, submitted_at};

const TARGET_X: f64 = 1.5;
const MS_PER_S: f64 = 1000.0;
const WINDOW_MS: i64 = 24 * 3_600_000;
const SECONDS_PER_MIN: f64 = 60.0;
const MAX_LOG_BYTES: u64 = 8 * 1024 * 1024;

static BUILD: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?-u:\b)(check|build|clippy)(?-u:\b)").ok());
static FINISHED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"Finished [^\n\r\x{2028}\x{2029}]* in (?:([0-9]+)m )?([0-9]+(?:\.[0-9]+)?)s").ok());
static LAND_PHASE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(&format!("^(commit|rebase|reverify|push|pin|pre-push gate)$|[{}]commit$", r"\t\n\x0B\x0C\r \xA0\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}")).ok()
});

fn matches(pattern: &Option<Regex>, text: &str) -> bool {
    pattern.as_ref().is_some_and(|p| p.is_match(text))
}

fn time_of(result: &Value, field: &str) -> f64 {
    result.get(field).and_then(Value::as_str).and_then(date_parse).map_or(f64::NAN, |ms| ms as f64)
}

fn text_of(value: Option<&Value>) -> String {
    value.map_or_else(|| "undefined".to_string(), js_value::string)
}

struct Job<'a> {
    result: &'a Value,
    wait: f64,
    run: f64,
}

fn rows<'a>(result: &'a Value, field: &str) -> &'a [Value] {
    result.get(field).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Whether `path` is under `dir`, by spelling alone.
fn inside(dir: &str, path: &str) -> bool {
    let style = Style::native();
    let rel = relative(style, dir, path);
    !rel.is_empty() && !jspath::is_absolute(style, &rel) && rel.split(['/', '\\']).next() != Some("..")
}

/// A name Windows opens as a device wherever it stands.
fn is_device_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = |prefix: &str| stem.strip_prefix(prefix).is_some_and(|n| n.len() == 1 && n != "0" && n.bytes().all(|b| b.is_ascii_digit()));
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT")
}

/// The end of a log a record names, only for a regular file under the checkout's target folder. A network or device
/// path is refused before any file call (`differences.json`).
fn read_log(log: &str, target_dir: &str) -> Option<Vec<u8>> {
    let style = Style::native();
    let network = log.starts_with("\\\\") || log.starts_with("//");
    let device = cfg!(windows) && log.split(['/', '\\']).any(is_device_name);
    if network || device || !jspath::is_absolute(style, log) {
        return None;
    }
    let path = jspath::normalize(style, log);
    if !std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file()) {
        return None;
    }
    // Compared as real paths: one folder has several spellings, and a linked folder on the way must not lead out.
    if !inside(&jspath::realpath(target_dir)?, &jspath::realpath(&path)?) {
        return None;
    }
    let mut file = std::fs::File::open(&path).ok()?;
    let past = file.metadata().ok()?.len().saturating_sub(MAX_LOG_BYTES);
    file.seek(SeekFrom::Start(past)).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_LOG_BYTES).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Cargo's `Finished ... in Xs` lines of the command's log, never more than the command took.
fn compile_ms(command: &Value, duration: f64, target_dir: &str) -> f64 {
    let log = command.get("log").filter(|l| js_value::truthy(Some(l))).and_then(Value::as_str);
    let Some(bytes) = log.and_then(|log| read_log(log, target_dir)) else { return 0.0 };
    let text = String::from_utf8_lossy(&bytes);
    let Some(finished) = FINISHED.as_ref() else { return 0.0 };
    let ms: f64 = finished
        .captures_iter(&text)
        .map(|found| {
            let part = |at: usize| found.get(at).and_then(|m| m.as_str().parse::<f64>().ok()).unwrap_or(0.0);
            (part(1) * SECONDS_PER_MIN + part(2)) * MS_PER_S
        })
        .sum();
    ms.min(duration)
}

/// A command's time that is not compiling; a build command is all compile.
fn warm_ms(command: &Value, target_dir: &str) -> f64 {
    let duration = command.get("durationMs").and_then(Value::as_f64).filter(|d| d.is_finite());
    let (false, Some(duration)) = (js_value::truthy(command.get("reusedFrom")), duration) else { return 0.0 };
    let cmd = command.get("cmd").filter(|c| js_value::truthy(Some(c))).map(js_value::string).unwrap_or_default();
    let build = if matches(&BUILD, &cmd) { duration } else { compile_ms(command, duration, target_dir) };
    duration - build
}

/// What the job would take alone: warm commands plus its land phases, else its run.
fn own_ms(job: &Job, target_dir: &str) -> f64 {
    let warm: f64 = rows(job.result, "commands").iter().map(|c| warm_ms(c, target_dir)).sum();
    let land: f64 = rows(job.result, "timings")
        .iter()
        .filter(|t| matches(&LAND_PHASE, &text_of(t.get("phase"))))
        .map(|t| js_value::number(t.get("ms")))
        .sum();
    let own = warm + land;
    if own == 0.0 || own.is_nan() { job.run } else { own }
}

fn quantile(mut list: Vec<f64>, q: f64) -> Option<f64> {
    list.sort_by(f64::total_cmp);
    let at = ((list.len() as f64 * q).floor() as usize).min(list.len().checked_sub(1)?);
    list.get(at).copied()
}

/// `Math.round(x * 10) / 10`, `-` for none, with `unit` after it.
fn tenths(value: Option<f64>, unit: &str) -> String {
    value.map_or_else(|| "-".to_string(), |v| format!("{}{unit}", jstext::number_text((v * 10.0 + 0.5).floor() / 10.0)))
}

fn share(part: usize, of: usize) -> Option<f64> {
    (of > 0).then(|| (part as f64 / of as f64 * 1000.0 + 0.5).floor() / 10.0)
}

fn status(job: &Job) -> String {
    text_of(job.result.get("status"))
}

fn line(results: &[Value], target_dir: &str) -> Option<String> {
    let jobs: Vec<Job> = results
        .iter()
        .map(|result| Job {
            result,
            wait: time_of(result, "startedAt") - submitted_at(&text_of(result.get("id"))),
            run: time_of(result, "finishedAt") - time_of(result, "startedAt"),
        })
        .filter(|job| job.wait >= 0.0 && job.run >= 0.0)
        .collect();
    if jobs.is_empty() {
        return None;
    }
    let greens: Vec<&Job> = jobs.iter().filter(|j| matches!(status(j).as_str(), "passed" | "landed")).collect();
    let settled: Vec<&Job> = jobs.iter().filter(|j| !matches!(status(j).as_str(), "cancelled" | "superseded")).collect();
    let failed = settled.iter().filter(|j| matches!(status(j).as_str(), "failed" | "gate" | "conflict" | "stale" | "dirty")).count();
    let owns: Vec<(f64, f64)> = greens.iter().map(|j| (j.wait, own_ms(j, target_dir))).collect();
    let meeting = owns.iter().filter(|(wait, own)| *wait <= TARGET_X * own).count();
    let waits: Vec<f64> = jobs.iter().map(|j| j.wait).collect();
    let stalls = jobs.iter().filter(|j| js_value::truthy(j.result.get("killed"))).count();
    Some(format!(
        "  broker 24h: {} jobs ({} green), wait median {} p90 {}, failed {}, {stalls} stall kill(s); ST-T904 {} of greens within {}x single-job time",
        jobs.len(),
        greens.len(),
        tenths(quantile(waits.clone(), 0.5).map(|w| w / MS_PER_S), "s"),
        tenths(quantile(waits, 0.9).map(|w| w / MS_PER_S), "s"),
        share(failed, settled.len()).map_or_else(|| "-".to_string(), |v| format!("{}%", jstext::number_text(v))),
        share(meeting, greens.len()).map_or_else(|| "-".to_string(), |v| format!("{}%", jstext::number_text(v))),
        jstext::number_text(TARGET_X),
    ))
}

/// The orient line for the last 24 hours, None when no job ran in them.
pub fn rollup_line(cfg: &BrokerConfig, now_ms: i64) -> Option<String> {
    let lanes = match cfg.lane {
        Some(_) => vec![cfg.clone()],
        None => lane_configs(&with_lane(cfg, None)),
    };
    let from = (now_ms - WINDOW_MS) as f64;
    let results: Vec<Value> = lanes
        .iter()
        .flat_map(|lane| load_results(&broker_paths(lane).results))
        .filter(|r| submitted_at(&text_of(r.get("id"))) >= from)
        .collect();
    line(&results, &cfg.target_dir)
}

#[cfg(test)]
#[path = "metrics_tests.rs"]
mod tests;
