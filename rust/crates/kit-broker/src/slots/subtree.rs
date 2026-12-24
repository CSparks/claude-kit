//! The live holder of a submodule tree's lock (scripts/broker/subtree.mjs). Taking and releasing the lock belong to the
//! daemon, which stays JavaScript.

use kit_base::jspath::{self, Style};
use serde_json::Value;

use super::build_slot_store::read_rec;
use crate::js_value;
use crate::lock::{hostname, pid_alive};

/// A record of another host counts as live: its process cannot be asked.
fn live_record(rec: &Value) -> bool {
    if !js_value::truthy(Some(rec)) {
        return false;
    }
    if rec.get("host").and_then(Value::as_str) != Some(hostname().as_str()) {
        return true;
    }
    rec.get("pid").and_then(Value::as_f64).is_some_and(|pid| js_value::is_integer(pid) && pid_alive(pid as i64))
}

/// The live holder record of `<target_dir>/broker/subtree/<name>.lock`; reads only.
pub fn live_tree_holder(target_dir: &str, name: &str) -> Option<Value> {
    let lock = jspath::join(Style::native(), &[target_dir, "broker", "subtree", &format!("{name}.lock")]);
    read_rec(&lock).filter(live_record)
}
