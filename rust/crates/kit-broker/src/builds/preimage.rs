//! The job in flight, as a hook reads it (`readInflight` of scripts/broker/preimage.mjs). The journal is the daemon's.

use kit_base::jspath::{self, Style};
use serde_json::Value;

use crate::config::{broker_paths, BrokerConfig};

pub fn read_inflight(cfg: &BrokerConfig) -> Option<Value> {
    let file = jspath::join(Style::native(), &[&broker_paths(cfg).home, "inflight.json"]);
    serde_json::from_str::<Value>(&String::from_utf8_lossy(&std::fs::read(file).ok()?)).ok().filter(|v| !v.is_null())
}
