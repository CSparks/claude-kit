//! A hook's payload. Reading the pipe belongs to the entry point; the command directory needs the shell reader, so the
//! caller resolves `shell_command` with it.

use serde_json::{Map, Value};

pub const SHELL_TOOLS: &[&str] = &["Bash", "PowerShell"];

/// The payload, `{}` when the text is not JSON.
pub fn parse_payload(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| Value::Object(Map::new()))
}

/// The command of a Bash or PowerShell payload.
pub fn shell_command(payload: &Value) -> Option<&str> {
    let tool = payload.get("tool_name")?.as_str()?;
    if !SHELL_TOOLS.contains(&tool) {
        return None;
    }
    payload.get("tool_input")?.get("command")?.as_str()
}
