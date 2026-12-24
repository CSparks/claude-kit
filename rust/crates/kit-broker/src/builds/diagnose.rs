//! The name one failing test is known by (`testKey` of scripts/broker/diagnose.mjs). Reading a build log is the
//! daemon's.

use serde_json::Value;

use crate::js_value;

pub fn test_key(test: &Value) -> String {
    let binary = test.get("binary").filter(|b| js_value::truthy(Some(b))).map(js_value::string).unwrap_or_default();
    format!("{binary}|{}", test.get("test").map_or_else(|| "undefined".to_string(), js_value::string))
}
