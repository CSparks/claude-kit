//! The session-start view of cargo build output (hooks/lib/build-tree.mjs). It reads the sweep's ledger and never walks
//! a build folder. The housekeeping hook takes it from here.

use kit_base::Env;
use serde_json::Value;

use super::ledger::all_measures;
use super::receipt::{last_receipt, unverified_alerts};
use super::status::{drive_status, session_lines};
use super::storage_config::{read_storage_config, storage_config_path};

/// Empty while every drive has room and the limits are enforced; else what is wrong, plus one alert per large unverified
/// build folder the last full pass found on a drive near its limit.
pub fn build_storage_lines(now_ms: i64, cwd: &str, env: &Env) -> Vec<String> {
    let cfg = read_storage_config(&storage_config_path(env));
    let near: Vec<String> = drive_status(&all_measures(env), &cfg, cwd).into_iter().filter(|d| d.near).map(|d| d.drive.id).collect();
    let unverified: Vec<Value> = last_receipt(env)
        .and_then(|last| last.get("unverifiedDirs").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .into_iter()
        .filter(|u| u.get("drive").and_then(Value::as_str).is_some_and(|drive| near.iter().any(|id| id == drive)))
        .collect();
    let mut lines = session_lines(now_ms, cwd, env);
    lines.extend(unverified_alerts(&unverified));
    lines
}

#[cfg(test)]
#[path = "build_tree_tests.rs"]
mod tests;
