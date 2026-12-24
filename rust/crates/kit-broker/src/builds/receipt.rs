//! The build sweep's last receipt and its alerts (scripts/build-sweep/receipt.mjs, the parts the session start reaches).
//! Writing and printing receipts is the sweep's own and stays JavaScript.

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::Value;

use crate::js_value;

pub const GIB: f64 = 1_073_741_824.0;
const UNVERIFIED_ALERT_BYTES: f64 = 10.0 * GIB;

/// The folder of the sweep's log, limits and ledger.
pub fn sweep_home(env: &Env) -> String {
    match env.non_empty("CLAUDE_KIT_SWEEP_HOME") {
        Some(dir) => dir.to_string(),
        None => jspath::join(Style::native(), &[&env.home_dir(), ".claude"]),
    }
}

/// `(bytes / GIB).toFixed(1)`: a tie rounds up.
pub fn gb(bytes: f64) -> String {
    let value = bytes / GIB;
    let quarters = value * 4.0;
    if quarters.fract() == 0.0 && (quarters % 2.0).abs() == 1.0 {
        return format!("{:.1}", (value * 10.0 + 0.5).floor() / 10.0);
    }
    format!("{value:.1}")
}

/// The newest logged receipt.
pub fn last_receipt(env: &Env) -> Option<Value> {
    let log = jspath::join(Style::native(), &[&sweep_home(env), "build-sweep.log"]);
    let text = String::from_utf8_lossy(&std::fs::read(log).ok()?).into_owned();
    let line = text.split('\n').filter(|l| !l.is_empty()).next_back()?;
    serde_json::from_str::<Value>(line).ok().filter(|v| !v.is_null())
}

/// Alert lines for the large build folders among `dirs` that the sweep will not touch.
pub fn unverified_alerts(dirs: &[Value]) -> Vec<String> {
    dirs.iter()
        .filter(|u| js_value::number(u.get("bytes")) >= UNVERIFIED_ALERT_BYTES)
        .map(|u| {
            let dir = u.get("dir").map_or_else(|| "undefined".to_string(), js_value::string);
            let held = gb(js_value::number(u.get("bytes")));
            format!("BUILD DIR NEVER SWEPT: {dir} holds {held} GB and has no cargo signature (CACHEDIR.TAG), so the sweep leaves it alone. Check it, then clear or tag it by hand.")
        })
        .collect()
}
