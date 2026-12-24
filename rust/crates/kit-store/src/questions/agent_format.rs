//! The one formatter for an agent-roster row (hooks/lib/agent-format.mjs). Every surface that lists agents prints the model
//! first; a row with no model prints `[model?]`.

use kit_base::{jstext, Env};
use serde_json::Value;

use crate::dispatch::agent_context::waste_flag;
use crate::dispatch::context_breakdown::Collapse;
use crate::dispatch::Row;
use crate::js::date_parse;
use crate::tickets::dispatch_ladder::Ladder;
use crate::tickets::model_tag::model_display;

pub const MODEL_UNKNOWN: &str = "[model?]";

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// A template literal's rendering of a row value.
fn shown(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The value rendered, when it is truthy.
fn present(row: &Row, key: &str) -> Option<String> {
    row.get(key).filter(|v| truthy(Some(v))).map(shown)
}

/// The display form of the model a row ran on: the dispatch's `model`, else the `resolvedModel` the harness reported.
pub fn row_model_display(row: &Row, ladder: Option<&Ladder>) -> String {
    let display = |key: &str| present(row, key).map_or_else(String::new, |raw| model_display(&raw, ladder));
    let named = display("model");
    if named.is_empty() {
        display("resolvedModel")
    } else {
        named
    }
}

pub fn model_tag(row: &Row, ladder: Option<&Ladder>) -> String {
    let display = row_model_display(row, ladder);
    if display.is_empty() {
        MODEL_UNKNOWN.to_string()
    } else {
        format!("[{display}]")
    }
}

fn id_text(row: &Row) -> String {
    row.get("id").map_or_else(|| "undefined".to_string(), shown)
}

/// How a notice names an agent: its id, then its model tag.
pub fn agent_ref(row: &Row, ladder: Option<&Ladder>) -> String {
    format!("{} {}", id_text(row), model_tag(row, ladder))
}

fn age_text(row: &Row, now_ms: i64, utc_offset_secs: i32) -> String {
    let stamp = present(row, "firstSeen").or_else(|| present(row, "ts")).unwrap_or_default();
    let Some(at) = date_parse(&stamp, utc_offset_secs) else { return String::new() };
    let minutes = ((now_ms - at) as f64 / 60000.0 + 0.5).floor().max(0.0) as i64;
    if minutes >= 60 {
        format!(" {}h{:02}m", minutes / 60, minutes % 60)
    } else {
        format!(" {minutes}m")
    }
}

pub struct LineOptions<'a> {
    pub now_ms: i64,
    pub utc_offset_secs: i32,
    /// Shortens the label to the caller's line budget.
    pub clip_task: &'a dyn Fn(&str) -> String,
    pub indent: &'a str,
    pub ladder: Option<&'a Ladder>,
    pub collapse: Collapse<'a>,
}

pub fn format_agent_line(row: &Row, options: &LineOptions, env: &Env) -> String {
    let task = (options.clip_task)(&present(row, "task").or_else(|| present(row, "summary")).unwrap_or_else(|| "?".to_string()));
    let mut status = present(row, "status").unwrap_or_else(|| "in-flight".to_string());
    if let Some(reason) = present(row, "reason").filter(|_| row.get("status").and_then(Value::as_str) == Some("killed")) {
        status.push_str(&format!(": {reason}"));
    }
    if truthy(row.get("resumed")) {
        status.push_str(" (resumed)");
    }
    let wip = match row.get("wip").and_then(Value::as_array) {
        Some(files) if !files.is_empty() => {
            let names: Vec<String> = files.iter().map(|f| if f.is_null() { String::new() } else { shown(f) }).collect();
            format!("  WIP: {}", names.join(", "))
        }
        _ => String::new(),
    };
    format!(
        "{}{} {}  {}  {status}{}{}  {task}{wip}{}",
        options.indent,
        model_tag(row, options.ladder),
        present(row, "scope").unwrap_or_else(|| "?".to_string()),
        id_text(row),
        age_text(row, options.now_ms, options.utc_offset_secs),
        if truthy(row.get("background")) { " bg" } else { "" },
        waste_flag(row, env, options.collapse)
    )
}

/// A dispatch row carries the brief's task; a row without one is a status update for an agent never recorded.
pub fn is_dispatch_row(row: &Row) -> bool {
    present(row, "task").is_some_and(|task| !jstext::trim(&task).is_empty())
}

/// Dispatch rows with no model recorded.
pub fn unlabelled_agents<'a>(rows: &'a [Row], ladder: Option<&Ladder>) -> Vec<&'a Row> {
    rows.iter().filter(|row| is_dispatch_row(row) && row_model_display(row, ladder).is_empty()).collect()
}

/// Status-only rows, counted apart so they never read as unlabelled dispatches.
pub fn status_only_agents(rows: &[Row]) -> Vec<&Row> {
    rows.iter().filter(|row| !is_dispatch_row(row)).collect()
}
