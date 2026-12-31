//! What one line of a transcript says of itself.

use std::collections::HashMap;

use serde_json::Value;

/// Values of these names tell nothing a reader looks for.
const NAMES_AND_MARKS: [&str; 8] = ["id", "type", "signature", "tool_use_id", "uuid", "source_uuid", "timestamp", "role"];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// UTC, `2026-12-30T17:31:02.123Z`; empty in a record without a time.
    pub at: String,
    pub main: String,
    /// The type of an attachment, the subtype of a system record.
    pub kind: String,
    /// The tools it calls, and those whose results it holds.
    pub tools: Vec<String>,
    pub hook: String,
    pub hook_event: String,
    pub model: String,
    /// Whether it holds the result of a call that failed.
    pub is_error: bool,
    pub text: String,
}

/// Reads the lines of one transcript in order: a result names its call, which came before it.
#[derive(Default)]
pub struct Reader {
    tool_of: HashMap<String, String>,
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Every text in a value, in order; of a call what it was given.
fn gather(value: &Value, into: &mut String) {
    match value {
        Value::Object(call) if text(value, "type") == "tool_use" => call.get("input").into_iter().for_each(|input| gather(input, into)),
        Value::String(text) if !text.is_empty() => {
            if !into.is_empty() {
                into.push('\n');
            }
            into.push_str(text);
        }
        Value::Array(items) => items.iter().for_each(|item| gather(item, into)),
        Value::Object(fields) => fields.iter().filter(|(name, _)| !NAMES_AND_MARKS.contains(&name.as_str())).for_each(|(_, item)| gather(item, into)),
        _ => {}
    }
}

impl Reader {
    pub fn read(&mut self, line: &str) -> serde_json::Result<Record> {
        let value: Value = serde_json::from_str(line)?;
        let none = Value::Null;
        let (message, attachment) = (value.get("message").unwrap_or(&none), value.get("attachment").unwrap_or(&none));
        let mut record = Record {
            at: text(&value, "timestamp").to_string(),
            main: text(&value, "type").to_string(),
            kind: [text(attachment, "type"), text(&value, "subtype")].into_iter().find(|kind| !kind.is_empty()).unwrap_or_default().to_string(),
            hook: text(attachment, "hookName").to_string(),
            hook_event: text(attachment, "hookEvent").to_string(),
            model: text(message, "model").to_string(),
            ..Record::default()
        };
        // Other records repeat whole messages.
        if matches!(record.main.as_str(), "assistant" | "user") {
            for block in message.get("content").and_then(Value::as_array).into_iter().flatten() {
                match text(block, "type") {
                    "tool_use" => {
                        self.tool_of.insert(text(block, "id").to_string(), text(block, "name").to_string());
                        record.tools.push(text(block, "name").to_string());
                    }
                    "tool_result" => {
                        record.tools.extend(self.tool_of.get(text(block, "tool_use_id")).cloned());
                        record.is_error |= block.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                    }
                    _ => {}
                }
            }
        }
        for part in [message.get("content"), value.get("content"), Some(attachment)].into_iter().flatten() {
            gather(part, &mut record.text);
        }
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_is_of_the_tool_that_was_called_and_a_repeated_message_calls_none() {
        let mut reader = Reader::default();
        let call = r#"{"type":"assistant","timestamp":"T","message":{"model":"m","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#;
        let called = reader.read(call).unwrap();
        assert_eq!((called.tools, called.model.as_str(), called.text.as_str()), (vec!["Bash".to_string()], "m", "ls"));
        let result = reader.read(r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"no","is_error":true}]}}"#).unwrap();
        assert_eq!((result.tools, result.is_error, result.text.as_str()), (vec!["Bash".to_string()], true, "no"));
        assert!(reader.read(&call.replace("\"assistant\"", "\"api-request-blob\"")).unwrap().tools.is_empty());
        assert!(reader.read("{\"type\":").is_err());
    }

    #[test]
    fn an_attachment_tells_its_kind_and_its_hook() {
        let record = Reader::default().read(r#"{"type":"attachment","attachment":{"type":"hook_success","hookName":"PreToolUse:Bash","hookEvent":"PreToolUse","stdout":"fine"}}"#).unwrap();
        assert_eq!((record.kind.as_str(), record.hook.as_str(), record.hook_event.as_str()), ("hook_success", "PreToolUse:Bash", "PreToolUse"));
        assert!(record.text.contains("fine"));
    }
}
