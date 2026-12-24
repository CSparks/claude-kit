//! The build storage of this machine, read from the ledger without walking anything (scripts/build-sweep/status.mjs,
//! the parts the session start reaches).

use kit_base::Env;
use serde_json::Value;

use crate::js_value;
use crate::slots::iso_time::date_parse;

use super::drives::{drive_of, Drive};
use super::ledger::all_measures;
use super::receipt::{gb, last_receipt};
use super::schedule::is_scheduled;
use super::storage_config::{limits_for, read_storage_config, storage_config_path, Limits, StorageConfig, ENFORCE};

const NEAR_SHARE: f64 = 0.9;
const STALE_DAYS: f64 = 3.0;
const MS_PER_DAY: f64 = 86_400_000.0;
const COMMAND: &str = "node <kit>/scripts/build-sweep.mjs";

#[derive(Clone, Debug, PartialEq)]
pub struct DriveStatus {
    pub drive: Drive,
    pub limits: Limits,
    pub output: f64,
    /// Bytes per project, in the order first measured.
    pub projects: Vec<(String, f64)>,
    pub near: bool,
}

pub fn drive_status(measures: &[Value], cfg: &StorageConfig, cwd: &str) -> Vec<DriveStatus> {
    let mut drives: Vec<DriveStatus> = Vec::new();
    for measure in measures {
        let profile = measure.get("profile").and_then(Value::as_str).unwrap_or("");
        let Some(drive) = drive_of(cwd, profile) else { continue };
        let at = match drives.iter().position(|d| d.drive.id == drive.id) {
            Some(at) => at,
            None => {
                let limits = limits_for(&drive.id, drive.total, cfg);
                drives.push(DriveStatus { drive, limits, output: 0.0, projects: Vec::new(), near: false });
                drives.len() - 1
            }
        };
        let total = js_value::number(measure.get("total"));
        let project = measure.get("project").map_or_else(|| "undefined".to_string(), js_value::string);
        drives[at].output += total;
        match drives[at].projects.iter_mut().find(|(name, _)| *name == project) {
            Some(row) => row.1 += total,
            None => drives[at].projects.push((project, total)),
        }
    }
    for d in &mut drives {
        d.near = d.output > d.limits.cap * NEAR_SHARE || d.drive.free < d.limits.free_target;
    }
    drives.sort_by_key(|d| d.drive.id.to_lowercase());
    drives
}

/// "road-generator 48.0 GB, marblequest 23.6 GB", largest first.
pub fn output_line(status: &DriveStatus) -> String {
    let mut projects = status.projects.clone();
    projects.sort_by(|a, b| b.1.total_cmp(&a.1));
    let line = projects.iter().map(|(name, bytes)| format!("{name} {} GB", gb(*bytes))).collect::<Vec<_>>().join(", ");
    if line.is_empty() { "none measured".to_string() } else { line }
}

fn room_line(d: &DriveStatus) -> String {
    format!(
        "{} {} GB free of {}, floor {}; build output {} GB, cap {}",
        d.drive.id,
        gb(d.drive.free),
        gb(d.drive.total),
        gb(d.limits.floor),
        gb(d.output),
        gb(d.limits.cap)
    )
}

/// The session-start lines: none while every drive has room and the limits are enforced.
pub fn session_lines(now_ms: i64, cwd: &str, env: &Env) -> Vec<String> {
    let mut lines = Vec::new();
    let cfg = read_storage_config(&storage_config_path(env));
    let last = last_receipt(env);
    let days = last.as_ref().map(|r| {
        let at = r.get("at").and_then(Value::as_str).and_then(date_parse);
        at.map_or(f64::NAN, |at| ((now_ms - at) as f64 / MS_PER_DAY).floor())
    });
    if !is_scheduled(env) {
        lines.push(format!("BUILD STORAGE NOT KEPT IN BOUNDS: the scheduled job is not installed. Install: {COMMAND} --install"));
    } else if days.is_none_or(|d| d >= STALE_DAYS) {
        let what = days.map_or_else(|| "has never run".to_string(), |d| format!("last ran {d}d ago"));
        lines.push(format!("BUILD STORAGE NOT KEPT IN BOUNDS: the scheduled job {what}. Check the task, or run: {COMMAND}"));
    }
    if !cfg.enforce {
        lines.push(format!("BUILD STORAGE LIMITS ARE ONLY REPORTED: nothing is deleted until \"mode\" is \"{ENFORCE}\" in {}", storage_config_path(env)));
    }
    for d in drive_status(&all_measures(env), &cfg, cwd).iter().filter(|d| d.near) {
        lines.push(format!("BUILD STORAGE NEAR ITS LIMIT: {} ({})", room_line(d), output_line(d)));
    }
    lines
}
