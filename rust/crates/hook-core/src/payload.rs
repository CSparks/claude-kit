//! The event Claude Code reports: its kind and its JSON fields, read the way the JavaScript hooks read them.

use std::fmt;
use std::sync::Arc;

use kit_base::kit_command::second_reading;
use kit_base::local_path::LocalPath;
use kit_base::stdin;
use kit_shell::continued_lines::readings;
use kit_shell::shell_segments::shell_of_tool;
use serde_json::{Map, Value};

/// The tools whose `command` a shell runs.
const COMMAND_TOOLS: [&str; 3] = ["Bash", "PowerShell", "Monitor"];
/// The fields that name a session's or an agent's transcript.
const TRANSCRIPT_FIELDS: [&str; 3] = ["transcript_path", "agent_transcript_path", "agentTranscriptPath"];
/// What a path without a drive is judged from.
const LOCAL_ROOT: &str = if cfg!(windows) { "C:\\" } else { "/" };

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
/// It holds the call as it was sent. A shell command that calls the kit's program has a second reading beside it, which
/// [`crate::readings::judged`] gives a check after the first; there a check that changes the call starts from
/// [`Payload::written_input`]. So has one with lines that go on, before it runs: the command with those lines joined.
#[derive(Clone, Debug, PartialEq)]
pub struct Payload {
    event: Event,
    value: Arc<Value>,
    tool_input: Arc<Map<String, Value>>,
    /// In a further reading: the input as it was sent.
    written: Option<Arc<Map<String, Value>>>,
    second: Option<Arc<Second>>,
    joined: Option<Arc<Payload>>,
}

/// The event without a transcript off the local drives, which every check then reads as none.
fn without_far_transcripts(mut value: Value) -> Value {
    let is_near = |file: &str| file.is_empty() || LocalPath::of(file, LOCAL_ROOT).is_some_and(|file| file.stays_local());
    for field in TRANSCRIPT_FIELDS {
        if value.get(field).and_then(Value::as_str).is_some_and(|file| !is_near(file)) {
            value[field] = Value::from("");
        }
    }
    value
}

/// The same event with its command by the names of the kit's commands.
#[derive(Debug, PartialEq)]
pub(crate) struct Second {
    pub payload: Payload,
    /// The programs read as the kit's.
    pub programs: Vec<String>,
}

impl Payload {
    /// Reads what `JSON.parse` reads, a lone surrogate included.
    pub fn parse(raw: &str) -> Result<Payload, PayloadError> {
        Payload::from_value(stdin::parse_payload(raw).map_err(PayloadError::Unread)?)
    }

    pub fn from_value(value: Value) -> Result<Payload, PayloadError> {
        let name = value.get("hook_event_name").and_then(Value::as_str).unwrap_or("");
        let event = Event::parse(name).ok_or_else(|| PayloadError::UnknownEvent(name.to_string()))?;
        let value = without_far_transcripts(value);
        let tool_input = value.get("tool_input").and_then(Value::as_object).cloned().unwrap_or_default();
        let sent = Payload { event, value: Arc::new(value), tool_input: Arc::new(tool_input), written: None, second: None, joined: None };
        if !COMMAND_TOOLS.contains(&sent.tool_name()) {
            return Ok(sent);
        }
        let joined = if event == Event::PreToolUse { sent.with_lines_joined().map(Arc::new) } else { None };
        Ok(Payload { second: sent.read_again(), joined, ..sent })
    }

    fn read_again(&self) -> Option<Arc<Second>> {
        let reading = second_reading(self.command())?;
        Some(Arc::new(Second { payload: self.with_command(reading.text), programs: reading.programs }))
    }

    fn with_lines_joined(&self) -> Option<Payload> {
        let command = readings(self.command(), shell_of_tool(self.tool_name())).pop().filter(|text| text != self.command())?;
        let joined = self.with_command(command);
        Some(Payload { second: joined.read_again(), ..joined })
    }

    fn with_command(&self, command: String) -> Payload {
        let mut tool_input = Map::clone(&self.tool_input);
        tool_input.insert("command".to_string(), Value::from(command));
        let mut value = Value::clone(&self.value);
        value["tool_input"] = Value::Object(tool_input.clone());
        let written = Some(self.written.as_ref().unwrap_or(&self.tool_input).clone());
        Payload { event: self.event, value: Arc::new(value), tool_input: Arc::new(tool_input), written, second: None, joined: None }
    }

    pub(crate) fn second(&self) -> Option<&Second> {
        self.second.as_deref()
    }

    /// The same event with the lines of its command that go on joined, `None` where none does.
    pub(crate) fn joined(&self) -> Option<&Payload> {
        self.joined.as_deref()
    }

    /// True for a further reading of a command, which a check has judged as sent by then.
    pub fn is_second_reading(&self) -> bool {
        self.written.is_some()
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
    fn a_transcript_on_another_machine_reads_as_none() {
        for field in TRANSCRIPT_FIELDS {
            let read = |file: &str| Payload::from_value(json!({ "hook_event_name": "Stop", field: file })).unwrap().text(field).to_string();
            for far in ["//host/share/a.jsonl", r"\\host\share\a.jsonl", r"\??\UNC\host\share\a.jsonl"] {
                assert_eq!(read(far), "", "{far}");
            }
            for near in ["/home/a/s1.jsonl", "s1.jsonl", ""] {
                assert_eq!(read(near), near);
            }
        }
    }

    #[test]
    fn a_shell_command_stays_as_sent_and_has_its_kit_commands_named_beside_it() {
        for tool in COMMAND_TOOLS {
            let input = json!({ "command": "cd x; kit.exe t status X done", "description": "d" });
            let sent = json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input });
            let payload = Payload::from_value(sent.clone()).unwrap();
            assert_eq!((payload.value(), Value::from(payload.tool_input().clone())), (&sent, input.clone()));
            let second = &payload.second().expect("a second reading").payload;
            let read = "cd x; kit.exe \nt status X done";
            assert_eq!((second.command(), &second.value()["tool_input"]["command"]), (read, &json!(read)));
            assert_eq!(Value::from(second.written_input().clone()), input);
            assert_eq!(second.as_written(&format!("export A=1; {read}")), "export A=1; cd x; kit.exe t status X done");
        }
        for (tool, command) in [("apply_patch", "kit t"), ("Bash", "git status")] {
            let other = json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": { "command": command } });
            assert_eq!(Payload::from_value(other).unwrap().second(), None);
        }
    }

    #[test]
    fn every_event_reads_back_from_its_name() {
        for event in Event::ALL {
            assert_eq!(Event::parse(event.name()), Some(event));
        }
    }
}
