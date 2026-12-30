//! How a verb about work items prints its answer (scripts/q-print.mjs): a list of rows, or named lists.

use kit_base::jstext::number_text;
use serde_json::{to_string_pretty, Value};

const NO_RESULTS: &str = "(no results)\n";

fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Number(number) => number.as_i64().map_or_else(|| number_text(number.as_f64().unwrap_or_default()), |whole| whole.to_string()),
        other => other.to_string(),
    }
}

fn line(row: &Value) -> String {
    match row {
        Value::Object(cells) => cells.values().map(text).collect::<Vec<_>>().join("  "),
        other => text(other),
    }
}

/// The whole output. A named value that is no list stands on its own line.
pub fn printed(answer: &Value, json: bool) -> String {
    if json {
        return format!("{}\n", to_string_pretty(answer).unwrap_or_default());
    }
    match answer {
        Value::Array(rows) if rows.is_empty() => NO_RESULTS.to_string(),
        Value::Array(rows) => rows.iter().map(|row| line(row) + "\n").collect(),
        Value::Object(lists) => lists
            .iter()
            .map(|(name, held)| match held {
                Value::Array(rows) => format!("{name}: {}\n{}", rows.len(), rows.iter().map(|row| format!("  {}\n", line(row))).collect::<String>()),
                value => format!("{name}: {}\n", text(value)),
            })
            .collect(),
        other => text(other) + "\n",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rows_and_named_lists_are_printed() {
        assert_eq!(printed(&json!([]), false), NO_RESULTS);
        assert_eq!(printed(&json!([{ "id": "A", "type": null, "n": 2, "score": 1.5 }]), false), "A    2  1.5\n");
        assert_eq!(printed(&json!({ "window": "x", "moved": [{ "id": "A" }, "… +1 more moves"] }), false), "window: x\nmoved: 2\n  A\n  … +1 more moves\n");
        assert_eq!(printed(&json!([]), true), "[]\n");
    }
}
