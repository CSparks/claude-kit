//! The build storage limits of this machine (scripts/build-sweep/storage-config.mjs).

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::Value;

use super::receipt::{sweep_home, GIB};

pub const ENFORCE: &str = "enforce";
const CAP_GB: f64 = 250.0;
const CAP_DRIVE_SHARE: f64 = 0.5;
const FLOOR_MIN_GB: f64 = 40.0;
const FLOOR_MAX_GB: f64 = 100.0;
const FLOOR_DRIVE_SHARE: f64 = 0.1;
const FLOOR_LARGEST_SHARE: f64 = 0.25;
const FREE_START_SHARE: f64 = 1.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pair {
    pub cap_gb: Option<f64>,
    pub floor_gb: Option<f64>,
    /// The free space a clearing starts under.
    pub start_gb: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StorageConfig {
    /// `enforce` clears and refuses; anything else only reports.
    pub enforce: bool,
    pub machine: Pair,
    /// Keyed by the upper-cased drive id; wins over the machine value.
    pub drives: Vec<(String, Pair)>,
}

/// The limits of one drive the session start reads, in bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub cap: f64,
    pub floor: f64,
    pub start_free: f64,
}

pub fn storage_config_path(env: &Env) -> String {
    jspath::join(Style::native(), &[&sweep_home(env), "claude-kit-build-storage.json"])
}

fn pair(raw: Option<&Value>) -> Pair {
    let positive = |name: &str| raw.and_then(|r| r.get(name)).and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0);
    Pair { cap_gb: positive("capGb"), floor_gb: positive("floorGb"), start_gb: positive("startGb") }
}

pub fn read_storage_config(file: &str) -> StorageConfig {
    let raw = std::fs::read(file).ok().and_then(|b| serde_json::from_str::<Value>(&String::from_utf8_lossy(&b)).ok()).unwrap_or(Value::Null);
    let drives = raw.get("drives").and_then(Value::as_object).map_or_else(Vec::new, |map| {
        map.iter().map(|(id, limits)| (id.to_uppercase(), pair(Some(limits)))).collect()
    });
    StorageConfig { enforce: raw.get("mode").and_then(Value::as_str) == Some(ENFORCE), machine: pair(Some(&raw)), drives }
}

pub fn limits_for(id: &str, total: f64, cfg: &StorageConfig) -> Limits {
    let id = id.to_uppercase();
    // A later key of the same upper-cased name replaces the earlier one.
    let own = cfg.drives.iter().rev().find(|(key, _)| *key == id).map(|(_, pair)| *pair).unwrap_or_default();
    let share = (FLOOR_MIN_GB * GIB).max(total * FLOOR_DRIVE_SHARE).min(FLOOR_MAX_GB * GIB).min(total * FLOOR_LARGEST_SHARE);
    let cap = own.cap_gb.or(cfg.machine.cap_gb).map_or_else(|| (CAP_GB * GIB).min(total * CAP_DRIVE_SHARE), |gb| gb * GIB);
    let floor = own.floor_gb.or(cfg.machine.floor_gb).map_or(share, |gb| gb * GIB);
    let start_free = own.start_gb.or(cfg.machine.start_gb).map_or(floor * FREE_START_SHARE, |gb| gb * GIB).max(floor);
    Limits { cap, floor, start_free }
}
