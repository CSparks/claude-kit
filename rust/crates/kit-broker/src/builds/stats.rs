//! The result files a hook's rollup reads (`submittedAt` and `loadResults` of scripts/broker/stats.mjs). The report
//! command stays JavaScript.

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use serde_json::Value;

use crate::js_value;

const BASE36: u32 = 36;

/// `parseInt(id.split('-')[1], 36)`: NaN when the part holds no leading digit.
pub fn submitted_at(id: &str) -> f64 {
    let Some(part) = id.split('-').nth(1) else { return f64::NAN };
    let part = part.trim_start_matches(jstext::is_space);
    let (sign, digits) = match part.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, part.strip_prefix('+').unwrap_or(part)),
    };
    let mut values = digits.chars().map_while(|c| c.to_digit(BASE36)).peekable();
    if values.peek().is_none() {
        return f64::NAN;
    }
    sign * values.fold(0.0, |total, digit| total * f64::from(BASE36) + f64::from(digit))
}

/// The parsed result files of `dir` that ran, in name order.
pub fn load_results(dir: &str) -> Vec<Value> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".json")).collect();
    names.sort_by(|a, b| jstext::cmp_utf16(a, b));
    names
        .iter()
        .filter_map(|name| {
            let bytes = std::fs::read(jspath::join(Style::native(), &[dir, name])).ok()?;
            serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)).ok()
        })
        .filter(|r| js_value::truthy(r.get("startedAt")) && js_value::truthy(r.get("finishedAt")))
        .filter(|r| submitted_at(&r.get("id").map_or_else(|| "undefined".to_string(), js_value::string)).is_finite())
        .collect()
}
