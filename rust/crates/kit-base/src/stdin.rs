//! A hook's payload. Reading the pipe belongs to the entry point (bytes that are not UTF-8 are read lossily, as Node
//! does); the command directory needs the shell reader, so the caller resolves `shell_command` with it.
//!
//! The JavaScript turns unreadable input into `{}` and its gates pass. Here the two cases are told apart, so a gate can
//! refuse a call whose payload it could not read.

use std::fmt;

use serde_json::Value;

use crate::jsjson;
use crate::jstext;

pub const SHELL_TOOLS: &[&str] = &["Bash", "PowerShell"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PayloadError {
    /// Nothing was sent; a hook runs with `{}`.
    NoInput,
    /// Something was sent and could not be read; a gate refuses.
    Unparsable(String),
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PayloadError::NoInput => write!(f, "the hook got no input"),
            PayloadError::Unparsable(why) => write!(f, "the hook input could not be read: {why}"),
        }
    }
}

impl std::error::Error for PayloadError {}

pub fn parse_payload(raw: &str) -> Result<Value, PayloadError> {
    if jstext::trim(raw).is_empty() {
        return Err(PayloadError::NoInput);
    }
    match jsjson::parse(raw) {
        Ok(payload) if payload.is_object() => Ok(payload),
        Ok(_) => Err(PayloadError::Unparsable("it is not a JSON object".to_string())),
        Err(why) => Err(PayloadError::Unparsable(why)),
    }
}

/// The command of a Bash or PowerShell payload.
pub fn shell_command(payload: &Value) -> Option<&str> {
    let tool = payload.get("tool_name")?.as_str()?;
    if !SHELL_TOOLS.contains(&tool) {
        return None;
    }
    payload.get("tool_input")?.get("command")?.as_str()
}
