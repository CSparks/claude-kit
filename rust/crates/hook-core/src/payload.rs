//! The event Claude Code reports: its kind and its JSON fields, read the way the JavaScript hooks read them.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use kit_base::kit_command::as_named;
use kit_base::stdin;
use serde_json::{Map, Value};

/// The tools whose `command` a shell runs.
const COMMAND_TOOLS: [&str; 3] = ["Bash", "PowerShell", "Monitor"];

/// The hook events the kit answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Event {
    PreToolUse,
    PostToolUse,
    PostToolUseFailure,
    UserPromptSubmit,
    SessionStart,
    PreCompact,
    SubagentStart,
    SubagentStop,
    Stop,
}

impl Event {
    pub const ALL: [Event; 9] = [
        Event::PreToolUse,
        Event::PostToolUse,
        Event::PostToolUseFailure,
        Event::UserPromptSubmit,
        Event::SessionStart,
        Event::PreCompact,
        Event::SubagentStart,
        Event::SubagentStop,
        Event::Stop,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Event::PreToolUse => "PreToolUse",
            Event::PostToolUse => "PostToolUse",
            Event::PostToolUseFailure => "PostToolUseFailure",
            Event::UserPromptSubmit => "UserPromptSubmit",
            Event::SessionStart => "SessionStart",
            Event::PreCompact => "PreCompact",
            Event::SubagentStart => "SubagentStart",
            Event::SubagentStop => "SubagentStop",
            Event::Stop => "Stop",
        }
    }

    pub fn parse(name: &str) -> Option<Event> {
        Event::ALL.into_iter().find(|event| event.name() == name)
    }

    /// True for an event whose refusal stops something. A payload that cannot be read is refused there, never passed.
    pub fn is_gate(self) -> bool {
        matches!(self, Event::PreToolUse | Event::Stop | Event::SubagentStop)
    }

    /// True when plain text on standard output reaches the agent, as `additionalContext` does.
    pub fn plain_text_is_context(self) -> bool {
        matches!(self, Event::SessionStart | Event::UserPromptSubmit)
    }

    /// True when `additionalContext` of this event reaches the agent.
    pub fn carries_context(self) -> bool {
        !matches!(self, Event::Stop | Event::SubagentStop | Event::PreCompact)
    }
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Why a payload could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PayloadError {
    /// Nothing was sent, or it was no JSON object.
    Unread(stdin::PayloadError),
    UnknownEvent(String),
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PayloadError::Unread(why) => why.fmt(f),
            PayloadError::UnknownEvent(name) => write!(f, "the hook input names no event the kit answers: \"{name}\""),
        }
    }
}

impl std::error::Error for PayloadError {}

/// One event. A text accessor gives "" for a field that is missing or no string. A clone shares the fields: every check of
/// the event has one.
///
/// Every reader gets a shell command with `kit <command>` as `<command>` ([`as_named`]), so a check knows the kit's
/// commands by their own names alone. A check that changes the call starts from [`Payload::written_input`].
#[derive(Clone, Debug, PartialEq)]
pub struct Payload {
    event: Event,
    value: Arc<Value>,
    tool_input: Arc<Map<String, Value>>,
    /// The input as it was sent, when its command reads otherwise.
    written: Option<Arc<Map<String, Value>>>,
}

/// The input as it was sent, when `value` now holds its command by the names of the kit's commands.
fn named(value: &mut Value) -> Option<Map<String, Value>> {
    let is_shell = value.get("tool_name").and_then(Value::as_str).is_some_and(|tool| COMMAND_TOOLS.contains(&tool));
    let input = value.get_mut("tool_input").filter(|_| is_shell)?.as_object_mut()?;
    let read = match as_named(input.get("command")?.as_str()?) {
        Cow::Borrowed(_) => return None,
        Cow::Owned(read) => read,
    };
    let written = input.clone();
    input.insert("command".to_string(), Value::from(read));
    Some(written)
}

impl Payload {
    /// Reads what `JSON.parse` reads, a lone surrogate included.
    pub fn parse(raw: &str) -> Result<Payload, PayloadError> {
        Payload::from_value(stdin::parse_payload(raw).map_err(PayloadError::Unread)?)
    }

    pub fn from_value(mut value: Value) -> Result<Payload, PayloadError> {
        let name = value.get("hook_event_name").and_then(Value::as_str).unwrap_or("");
        let event = Event::parse(name).ok_or_else(|| PayloadError::UnknownEvent(name.to_string()))?;
        let written = named(&mut value).map(Arc::new);
        let tool_input = value.get("tool_input").and_then(Value::as_object).cloned().unwrap_or_default();
        Ok(Payload { event, value: Arc::new(value), tool_input: Arc::new(tool_input), written })
    }

    pub fn event(&self) -> Event {
        self.event
    }

    /// The whole payload, for a library function that takes the JSON.
    pub fn value(&self) -> &Value {
        &self.value
    }

    pub fn get(&self, field: &str) -> Option<&Value> {
        self.value.get(field)
    }

    pub fn text(&self, field: &str) -> &str {
        self.get(field).and_then(Value::as_str).unwrap_or("")
    }

    pub fn flag(&self, field: &str) -> bool {
        self.get(field).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn session_id(&self) -> &str {
        self.text("session_id")
    }

    /// The working directory the event names; [`crate::Call::cwd`] is the one a check uses.
    pub fn cwd(&self) -> &str {
        self.text("cwd")
    }

    pub fn permission_mode(&self) -> &str {
        self.text("permission_mode")
    }

    /// The tool of a tool event.
    pub fn tool_name(&self) -> &str {
        self.text("tool_name")
    }

    pub fn tool_use_id(&self) -> &str {
        self.text("tool_use_id")
    }

    /// The tool's arguments, empty when the event has none or they are no object.
    pub fn tool_input(&self) -> &Map<String, Value> {
        &self.tool_input
    }

    /// The tool's arguments as they were sent: what a check that changes the call hands back.
    pub fn written_input(&self) -> &Map<String, Value> {
        self.written.as_ref().unwrap_or(&self.tool_input)
    }

    /// The command as it was sent.
    pub fn written_command(&self) -> &str {
        self.written_input().get("command").and_then(Value::as_str).unwrap_or("")
    }

    /// `changed`, the command with something put in front, as a change of the command that was sent.
    pub fn as_written(&self, changed: &str) -> String {
        let front = changed.strip_suffix(self.command());
        front.map_or_else(|| changed.to_string(), |front| format!("{front}{}", self.written_command()))
    }

    pub fn input_text(&self, field: &str) -> &str {
        self.tool_input.get(field).and_then(Value::as_str).unwrap_or("")
    }

    /// The command of a Bash, PowerShell or Monitor call.
    pub fn command(&self) -> &str {
        self.input_text("command")
    }

    /// The file a Write, Edit or Read call names.
    pub fn file_path(&self) -> &str {
        self.input_text("file_path")
    }

    /// PostToolUse: what the tool gave.
    pub fn tool_response(&self) -> Option<&Value> {
        self.get("tool_response")
    }

    /// PostToolUseFailure: what went wrong.
    pub fn error(&self) -> &str {
        self.text("error")
    }

    /// UserPromptSubmit: the words typed.
    pub fn prompt(&self) -> &str {
        self.text("prompt")
    }

    /// SessionStart: startup, resume, clear or compact.
    pub fn source(&self) -> &str {
        self.text("source")
    }

    /// PreCompact: manual or auto.
    pub fn trigger(&self) -> &str {
        self.text("trigger")
    }

    /// Stop and SubagentStop: true when this stop follows a refusal of the last one.
    pub fn stop_hook_active(&self) -> bool {
        self.flag("stop_hook_active")
    }

    /// Stop and SubagentStop: the closing reply.
    pub fn last_assistant_message(&self) -> &str {
        self.text("last_assistant_message")
    }

    /// SubagentStart and SubagentStop, and any event of a subagent.
    pub fn agent_type(&self) -> &str {
        self.text("agent_type")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_payload_that_cannot_be_read_is_an_error_and_never_an_empty_event() {
        assert!(matches!(Payload::parse("not json at all"), Err(PayloadError::Unread(stdin::PayloadError::Unparsable(_)))));
        assert!(matches!(Payload::parse("[1]"), Err(PayloadError::Unread(stdin::PayloadError::Unparsable(_)))));
        assert_eq!(Payload::parse(""), Err(PayloadError::Unread(stdin::PayloadError::NoInput)));
        assert_eq!(Payload::parse("{}"), Err(PayloadError::UnknownEvent(String::new())));
        assert_eq!(Payload::parse(r#"{"hook_event_name":"Setup"}"#), Err(PayloadError::UnknownEvent("Setup".into())));
    }

    #[test]
    fn a_command_with_a_lone_surrogate_is_read_as_node_reads_it() {
        let raw = r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"echo \ud83d done"}}"#;
        assert_eq!(Payload::parse(raw).unwrap().command(), "echo \u{fffd} done");
    }

    #[test]
    fn a_field_of_the_wrong_type_reads_as_missing() {
        let payload = Payload::from_value(json!({
            "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": 7, "description": "x" }, "session_id": null
        }))
        .unwrap();
        assert_eq!((payload.command(), payload.input_text("description"), payload.session_id()), ("", "x", ""));
        let bare = Payload::from_value(json!({ "hook_event_name": "Stop", "tool_input": "text" })).unwrap();
        assert!(bare.tool_input().is_empty() && !bare.stop_hook_active());
    }

    #[test]
    fn every_reader_of_a_shell_command_gets_the_kit_s_commands_by_their_own_names() {
        for tool in COMMAND_TOOLS {
            let input = json!({ "command": "cd x; kit.exe t status X done", "description": "d" });
            let sent = json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input });
            let payload = Payload::from_value(sent).unwrap();
            let read = "cd x; t status X done";
            assert_eq!(payload.command(), read);
            assert_eq!((&payload.tool_input()["command"], &payload.value()["tool_input"]["command"]), (&json!(read), &json!(read)));
            assert_eq!(Value::from(payload.written_input().clone()), input);
            assert_eq!(payload.as_written(&format!("export A=1; {read}")), "export A=1; cd x; kit.exe t status X done");
        }
        let edit = json!({ "hook_event_name": "PreToolUse", "tool_name": "apply_patch", "tool_input": { "command": "kit t" } });
        assert_eq!(Payload::from_value(edit).unwrap().command(), "kit t");
    }

    #[test]
    fn every_event_reads_back_from_its_name() {
        for event in Event::ALL {
            assert_eq!(Event::parse(event.name()), Some(event));
        }
    }
}
