//! `--status`: the build storage of this machine, read from the ledger without walking anything.

use kit_base::Env;
use kit_broker::builds::ledger::all_measures;
use kit_broker::builds::receipt::{gb, last_receipt};
use kit_broker::builds::schedule::is_scheduled;
use kit_broker::builds::status::{drive_status, output_line, room_line, COMMAND};
use kit_broker::builds::storage_config::{read_storage_config, storage_config_path};
use serde_json::Value;

use crate::ledger::Ledger;
use crate::told;

fn minute(at: &Value) -> String {
    told::minute(at.as_str().unwrap_or(""))
}

fn clearing_line(last: &Value) -> String {
    if last.is_null() {
        return "never cleared under these limits".to_string();
    }
    let short = last["short"].as_f64().filter(|short| *short > 0.0).map_or_else(String::new, |short| format!(", still {} GB short", gb(short)));
    let bytes = gb(last["bytes"].as_f64().unwrap_or(0.0));
    format!("last cleared {} UTC ({}): {} item(s), {bytes} GB{short}", minute(&last["at"]), last["trigger"].as_str().unwrap_or(""), last["removed"])
}

pub fn status_lines(cwd: &str, env: &Env) -> Vec<String> {
    let path = storage_config_path(env);
    let cfg = read_storage_config(&path);
    let limits = if cfg.enforce { "enforced" } else { "only reported, nothing is deleted" };
    let job = if is_scheduled(env) { "installed" } else { "NOT installed" };
    let last = last_receipt(env).map_or_else(|| "never".to_string(), |last| format!("{} UTC", minute(&last["at"])));
    let mut lines = vec![format!("build storage: limits are {limits} ({path}); the scheduled job is {job}; last run {last}")];
    let ledger = Ledger::of(env);
    let drives = drive_status(&all_measures(env), &cfg, cwd);
    if drives.is_empty() {
        lines.push(format!("nothing measured yet: {COMMAND} --dry-run"));
    }
    for d in &drives {
        let under = if d.drive.free < d.limits.floor { "  UNDER ITS FLOOR" } else { "" };
        let over = if d.output > d.limits.cap { "  OVER ITS CAP" } else { "" };
        lines.push(format!("{}{under}{over}", room_line(d)));
        lines.push(format!("  {}", output_line(d)));
        lines.push(format!("  {}", clearing_line(&ledger.drive(&d.drive.id)["lastClearing"])));
    }
    lines
}
