//! The status line: whether the kit's checks run in the session, the model, how full its context is, and the plan's usage.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::served_mark::claude_home;
use kit_base::Env;
use serde_json::Value;

mod gates;
mod session;
mod usage;

use session::Session;

const GATES_OFF: &str = "KIT GATES OFF: exit, then claude --resume";
const NO_NUMBER: &str = "–";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn percent(value: &Value) -> Option<String> {
    value.as_f64().map(|number| format!("{}%", number.round()))
}

/// The line for what Claude Code gives as `input`. Nothing that cannot be read or written keeps it from being drawn.
pub fn draw(input: &Value, env: &Env, now_ms: i64) -> String {
    let home = claude_home(env);
    let session = Path::new(&home).is_dir().then(|| Session::note(input, &home)).flatten();
    let usage = usage::update(input, session.as_ref().is_some_and(|session| session.was_heard), &home, now_ms);
    let mut parts = Vec::new();
    if session.is_some_and(|session| gates::are_off(input, &session, env)) {
        parts.push(GATES_OFF.to_string());
    }
    parts.push(format!("[{}]", input["model"]["display_name"].as_str().unwrap_or("Claude")));
    parts.extend(percent(&input["context_window"]["used_percentage"]).map(|full| format!("ctx {full}")));
    let window = |name: &str| percent(&usage[name]["used_percentage"]);
    let (hours, days) = (window(usage::FIVE_HOUR), window(usage::SEVEN_DAY));
    if hours.is_some() || days.is_some() {
        let shown = |number: Option<String>| number.unwrap_or_else(|| NO_NUMBER.to_string());
        parts.push(format!("5h {} · 7d {}", shown(hours), shown(days)));
    }
    parts.join(" | ")
}

#[cfg(test)]
mod tests;
