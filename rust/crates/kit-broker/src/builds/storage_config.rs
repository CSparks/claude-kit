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
const CAP_TARGET_SHARE: f64 = 0.85;
const FREE_START_SHARE: f64 = 1.5;
const FREE_TARGET_SHARE: f64 = 2.0;
const STOP_SHARE: f64 = 0.25;
const IDLE_DAYS: f64 = 14.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pair {
    pub cap_gb: Option<f64>,
    pub floor_gb: Option<f64>,
    /// The free space a clearing starts under.
    pub start_gb: Option<f64>,
    /// The free space it stops at.
    pub target_gb: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StorageConfig {
    /// `enforce` clears and refuses; anything else only reports.
    pub enforce: bool,
    /// A whole build folder that is no primary target and was unused this long goes even inside the limits.
    pub idle_days: f64,
    pub machine: Pair,
    /// Keyed by the upper-cased drive id; wins over the machine value.
    pub drives: Vec<(String, Pair)>,
}

/// The limits of one drive, in bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub cap: f64,
    pub floor: f64,
    /// Where a clearing for the cap stops.
    pub cap_target: f64,
    /// A clearing starts under this free space, while builds still have room.
    pub start_free: f64,
    /// Where it stops: the margin builds use before the next one.
    pub free_target: f64,
    /// A running build is stopped under this free space.
    pub stop_at: f64,
}

pub fn storage_config_path(env: &Env) -> String {
    jspath::join(Style::native(), &[&sweep_home(env), "claude-kit-build-storage.json"])
}

fn positive(raw: Option<&Value>, name: &str) -> Option<f64> {
    raw.and_then(|r| r.get(name)).and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0)
}

fn pair(raw: Option<&Value>) -> Pair {
    let positive = |name: &str| positive(raw, name);
    Pair { cap_gb: positive("capGb"), floor_gb: positive("floorGb"), start_gb: positive("startGb"), target_gb: positive("targetGb") }
}

pub fn read_storage_config(file: &str) -> StorageConfig {
    let raw = std::fs::read(file).ok().and_then(|b| serde_json::from_str::<Value>(&String::from_utf8_lossy(&b)).ok()).unwrap_or(Value::Null);
    let drives = raw.get("drives").and_then(Value::as_object).map_or_else(Vec::new, |map| {
        map.iter().map(|(id, limits)| (id.to_uppercase(), pair(Some(limits)))).collect()
    });
    let enforce = raw.get("mode").and_then(Value::as_str) == Some(ENFORCE);
    StorageConfig { enforce, idle_days: positive(Some(&raw), "idleDays").unwrap_or(IDLE_DAYS), machine: pair(Some(&raw)), drives }
}

pub fn limits_for(id: &str, total: f64, cfg: &StorageConfig) -> Limits {
    let id = id.to_uppercase();
    // A later key of the same upper-cased name replaces the earlier one.
    let own = cfg.drives.iter().rev().find(|(key, _)| *key == id).map(|(_, pair)| *pair).unwrap_or_default();
    let share = (FLOOR_MIN_GB * GIB).max(total * FLOOR_DRIVE_SHARE).min(FLOOR_MAX_GB * GIB).min(total * FLOOR_LARGEST_SHARE);
    let cap = own.cap_gb.or(cfg.machine.cap_gb).map_or_else(|| (CAP_GB * GIB).min(total * CAP_DRIVE_SHARE), |gb| gb * GIB);
    let floor = own.floor_gb.or(cfg.machine.floor_gb).map_or(share, |gb| gb * GIB);
    let start_free = own.start_gb.or(cfg.machine.start_gb).map_or(floor * FREE_START_SHARE, |gb| gb * GIB).max(floor);
    let free_target = own.target_gb.or(cfg.machine.target_gb).map_or(floor * FREE_TARGET_SHARE, |gb| gb * GIB).max(start_free);
    Limits { cap, floor, cap_target: cap * CAP_TARGET_SHARE, start_free, free_target, stop_at: floor * STOP_SHARE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drive_value_wins_over_the_machines_and_a_bad_one_does_not_count() {
        let drive = |gb: f64, cfg: &StorageConfig, id: &str| {
            let at = limits_for(id, gb * GIB, cfg);
            [at.cap, at.floor, at.start_free, at.free_target].map(|bytes| (bytes / GIB).round())
        };
        let none = read_storage_config("/no/such/file.json");
        assert!(!none.enforce && none.idle_days == 14.0);
        assert_eq!(drive(466.0, &none, "E:"), [233.0, 47.0, 70.0, 93.0]);
        assert_eq!(drive(15000.0, &none, "E:"), [250.0, 100.0, 150.0, 200.0]);
        assert_eq!(drive(100.0, &none, "E:"), [50.0, 25.0, 38.0, 50.0]);
        let file = std::env::temp_dir().join(format!("kit-storage-config-{}.json", std::process::id()));
        std::fs::write(&file, r#"{"mode":"enforce","idleDays":3,"capGb":80,"floorGb":-5,"drives":{"e:":{"floorGb":12,"targetGb":60}}}"#).unwrap();
        let own = read_storage_config(&file.to_string_lossy());
        std::fs::remove_file(&file).unwrap();
        assert!(own.enforce && own.idle_days == 3.0);
        assert_eq!((drive(466.0, &own, "E:"), drive(466.0, &own, "D:")), ([80.0, 12.0, 18.0, 60.0], [80.0, 47.0, 70.0, 93.0]));
    }
}
