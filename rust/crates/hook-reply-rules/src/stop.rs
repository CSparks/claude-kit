//! What every Stop hook takes from its call: the payload's fields, the transcript digest and the closing reply.

use std::sync::Arc;

use hook_core::Call;
use kit_base::jspath::Style;
use kit_base::jstext;
use kit_base::local_path::is_local;
use kit_store::dispatch::turn_text::TurnText;
use kit_store::exclusions::marker_excluded_lines;
use kit_store::transcript::{shared, Digest};
use serde_json::Value;

/// JavaScript truthiness of a payload field.
pub fn set(call: &Call, key: &str) -> bool {
    match call.payload.value().get(key) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

pub fn field<'a>(call: &'a Call, key: &str) -> &'a str {
    call.payload.value().get(key).and_then(Value::as_str).unwrap_or("")
}

/// `p.session_id || 'nosession'`.
pub fn session(call: &Call) -> &str {
    Some(field(call, "session_id")).filter(|s| !s.is_empty()).unwrap_or("nosession")
}

/// The digest of the payload's `transcript_path`, read once for all hooks of the event. `None` when the payload names
/// none or it cannot be read.
pub fn digest(call: &Call) -> Option<Arc<Digest>> {
    let path = field(call, "transcript_path");
    (!path.is_empty() && is_local(path, Style::native())).then(|| shared(&call.env, path)).flatten()
}

/// The reply the payload carries, else the newest text block of the turn.
pub fn closing_text(call: &Call, turn: Option<&TurnText>) -> String {
    let carried = field(call, "last_assistant_message");
    if !jstext::trim(carried).is_empty() {
        return carried.to_string();
    }
    let newest = turn.and_then(|t| t.blocks.iter().rev().find(|b| b.kind == "text"));
    newest.map(|b| b.text.clone()).unwrap_or_default()
}

/// The text without the lines a `claude-kit-ignore` marker takes out of `check_id`; with `marker_lines` the marker
/// lines go too.
pub fn unmarked(text: &str, check_id: &str, marker_lines: bool) -> String {
    let excluded = marker_excluded_lines(text, check_id);
    if excluded.whole_file {
        return String::new();
    }
    let kept = text.split('\n').enumerate().filter(|(i, line)| !excluded.lines.contains(&(i + 1)) && !(marker_lines && line.contains("claude-kit-ignore")));
    kept.map(|(_, line)| line).collect::<Vec<_>>().join("\n")
}
