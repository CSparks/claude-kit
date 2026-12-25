//! Whether a tool result in a transcript says that a hook refused the call (hooks/lib/refused-result.mjs). Every reader
//! asks here.
//!
//! A command hook's refusal reads `PreToolUse:<tool> hook error`. One from the hooks module stands in `<tool_use_error>`,
//! as do Claude Code's own errors: the row tells them apart by the kind of denial. A row a compaction copied names no
//! kind, so there the first line has to hold the kit's word.

use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;
use serde_json::Value;

const OWN_ERROR: &str = "<tool_use_error>";
const DENIED: &str = "permission-rule";

static COMMAND_HOOK: LazyLock<Regex> = LazyLock::new(|| {
    let space = crate::dispatch::JS_SPACE;
    Regex::new(&format!(r"^[{space}]*PreToolUse:[^{space}]+ hook error")).expect("a fixed pattern")
});
static BLOCK_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u:\b)BLOCK(?:ED| TRIAGE)(?-u:\b)").expect("a fixed pattern"));

/// The text of a tool result block.
pub fn result_text(block: &Value) -> String {
    let text = |part: &Value| part.get("text").and_then(Value::as_str).map(str::to_string);
    match block.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts.iter().filter_map(text).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// The kind of denial the row names for this block: in a saved transcript on the row, in the output stream by call.
fn denial<'a>(row: &'a Value, block: &Value) -> Option<&'a str> {
    let by_call = || {
        let calls = row.get("tool_result_meta")?.as_array()?;
        calls.iter().find(|call| call.get("id") == block.get("tool_use_id"))?.get("non_execution_kind")
    };
    row.get("toolDenialKind").or_else(by_call).and_then(Value::as_str)
}

/// True when `block`, a tool result of `row`, is a hook's refusal of the call.
pub fn is_refusal(row: &Value, block: &Value) -> bool {
    let text = result_text(block);
    if COMMAND_HOOK.is_match(&text) {
        return true;
    }
    let Some(inner) = text.strip_prefix(OWN_ERROR) else { return false };
    let copied = row.get("toolUseResult").is_none() && row.get("tool_result_meta").is_none();
    denial(row, block) == Some(DENIED) || (copied && names_block(jstext::trim(inner).split('\n').next().unwrap_or("")))
}

/// The text holds the word a kit refusal opens with.
pub fn names_block(text: &str) -> bool {
    BLOCK_WORD.is_match(text)
}
