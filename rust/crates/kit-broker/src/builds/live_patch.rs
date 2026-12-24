//! Whether the maintainer's checkout is patched right now (`liveLine` of scripts/broker/live-patch.mjs). Marking it is
//! the daemon's.

use kit_base::jspath::{self, Style};
use serde_json::{json, Map, Value};

use crate::config::{broker_paths, BrokerConfig};
use crate::js_value;

/// `String(value).slice(11, 19)`: the time of day of an ISO stamp.
fn time_of_day(value: Option<&Value>) -> String {
    let text = value.map_or_else(|| "undefined".to_string(), js_value::string);
    let units: Vec<u16> = text.encode_utf16().skip(11).take(8).collect();
    String::from_utf16_lossy(&units)
}

pub fn live_line(cfg: &BrokerConfig) -> String {
    let file = jspath::join(Style::native(), &[&broker_paths(cfg).home, "live-patched.json"]);
    let marker = std::fs::read(file).ok().and_then(|b| serde_json::from_str::<Value>(&String::from_utf8_lossy(&b)).ok());
    let Some(marker) = marker else { return "live tree: landed code only".to_string() };
    let mut state = Map::new();
    state.insert("patched".to_string(), json!(true));
    if let Value::Object(fields) = marker {
        state.extend(fields);
    }
    if !js_value::truthy(state.get("patched")) {
        return "live tree: landed code only".to_string();
    }
    let field = |name: &str| state.get(name).map_or_else(|| "undefined".to_string(), js_value::string);
    format!("live tree: PATCHED by {} ({}) since {}Z", field("id"), field("why"), time_of_day(state.get("since")))
}
