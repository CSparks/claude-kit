//! Starts the daily upkeep of the index folder (scripts/code-index-sweep.mjs): it removes the indexes of folders that are
//! gone and compacts the rest. Only the published kit starts it.

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use kit_base::detached::spawn_in;
use kit_base::local_files;
use kit_base::runtime_path::is_sealed_runtime;

use super::roots::{cache_dir, has_own_cache_dir};
use crate::ctx::{join, Ctx};

const STAMP_FILE: &str = "sweep.stamp";
const DAY_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
const SWEEP: &str = "scripts/code-index-sweep.mjs";

/// Starts the upkeep in the background when the last one is a day old. A failure leaves it to a later call.
pub fn start_when_due(ctx: &Ctx) {
    let kit = local_files::real(&ctx.kit_root).unwrap_or_else(|| ctx.kit_root.clone());
    if has_own_cache_dir(&ctx.env) || !is_sealed_runtime(&kit, &ctx.cwd, &ctx.env) {
        return;
    }
    let dir = cache_dir(&ctx.env);
    let stamp = join(&[&dir, STAMP_FILE]);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |since| since.as_secs_f64() * 1000.0).floor();
    let last = local_files::read(&stamp).ok().and_then(|text| String::from_utf8_lossy(&text).trim().parse::<f64>().ok());
    if last.is_some_and(|last| now - last < DAY_MS) {
        return;
    }
    if fs::write(&stamp, now.to_string()).is_ok() {
        let _ = spawn_in(&kit, "node", &[&join(&[&kit, SWEEP]), "--run"], &ctx.env);
    }
}
