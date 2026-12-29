//! What Codex is told of an event. Codex takes an answer it cannot read, or one with a field it does not support, as a failed
//! hook and goes on with the call, so nothing the hooks print is passed on: the answer is JSON of the few fields Codex knows, or
//! nothing. The program ends with 0 when it refuses too, for a PowerShell between it and Codex can make another code of a 2;
//! and the JSON is plain ASCII, for that shell reads and writes the text again.

use hook_core::Event;
use kit_base::jstext;
use serde_json::{json, Map, Value};

use crate::said::Said;

/// Those Codex has no refusal for.
const NOT_REFUSED: [Event; 3] = [Event::SessionStart, Event::SubagentStart, Event::PreCompact];

fn ascii(json: &str) -> String {
    let mut text = String::with_capacity(json.len());
    for unit in json.encode_utf16() {
        match u8::try_from(unit) {
            Ok(byte) if byte.is_ascii() => text.push(char::from(byte)),
            _ => text.push_str(&format!("\\u{unit:04x}")),
        }
    }
    text
}

/// What the program prints. `command` is that of a shell call: only another command is a change Codex can make.
pub fn reply(mut said: Said, event: Event, command: Option<&str>) -> String {
    if event == Event::PreToolUse {
        said.refusals.extend(said.stop.take());
    }
    if NOT_REFUSED.contains(&event) {
        let refusals = std::mem::take(&mut said.refusals);
        said.context.extend(refusals.iter().cloned());
        said.notes.extend(refusals);
    }
    let mut document = Map::new();
    let mut output = Map::new();
    let refusal = said.refusals.join("\n");
    if !refusal.is_empty() && event == Event::PreToolUse {
        output.insert("permissionDecision".into(), "deny".into());
        output.insert("permissionDecisionReason".into(), refusal.as_str().into());
    } else if !refusal.is_empty() {
        document.insert("decision".into(), "block".into());
        document.insert("reason".into(), refusal.as_str().into());
    }
    if event.carries_context() && !said.context.is_empty() {
        output.insert("additionalContext".into(), said.context.join("\n").into());
    }
    let changed = said.input.as_ref().and_then(|input| input["command"].as_str());
    if let Some(changed) = changed.filter(|changed| event == Event::PreToolUse && refusal.is_empty() && command.is_some_and(|command| command != *changed)) {
        // For Codex this is the form of a change and no approval: that is asked for apart.
        output.insert("permissionDecision".into(), "allow".into());
        output.insert("updatedInput".into(), json!({ "command": changed }));
    }
    if !output.is_empty() {
        output.insert("hookEventName".into(), event.name().into());
        document.insert("hookSpecificOutput".into(), output.into());
    }
    if !said.notes.is_empty() {
        document.insert("systemMessage".into(), said.notes.join("\n").into());
    }
    if let Some(why) = said.stop {
        document.insert("continue".into(), false.into());
        document.insert("stopReason".into(), why.into());
    }
    if document.is_empty() { String::new() } else { ascii(&jstext::to_json(&Value::from(document))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replied(event: Event, status: i64, stdout: &str, stderr: &str) -> String {
        let mut said = Said::default();
        said.hear(event, &json!({ "status": status, "stdout": stdout, "stderr": stderr }));
        reply(said, event, Some("ls"))
    }

    fn printed(event: Event, stdout: &str) -> Value {
        let reply = replied(event, 0, stdout, "a warning");
        if reply.is_empty() { Value::Null } else { serde_json::from_str(&reply).unwrap() }
    }

    #[test]
    fn every_way_to_refuse_is_the_one_codex_takes_with_a_reason() {
        let denied = |reason: &str| json!({ "hookSpecificOutput": { "permissionDecision": "deny", "permissionDecisionReason": reason, "hookEventName": "PreToolUse" } }).to_string();
        let ways = [
            replied(Event::PreToolUse, 2, "", "why"),
            replied(Event::PreToolUse, 0, r#"{"hookSpecificOutput":{"permissionDecision":"deny","permissionDecisionReason":"why","updatedInput":{"command":"x"}}}"#, ""),
            replied(Event::PreToolUse, 0, r#"{"hookSpecificOutput":{"permissionDecision":"ask","permissionDecisionReason":"why"}}"#, ""),
            replied(Event::PreToolUse, 0, r#"{"continue":false,"stopReason":"why"}"#, ""),
        ];
        for way in ways {
            assert_eq!(way, denied("why"));
        }
        assert_eq!(replied(Event::PreToolUse, 2, "", "  "), denied("BLOCKED: a check refused this and gave no reason."), "Codex takes a refusal without a text as a failure");
        for way in [replied(Event::Stop, 2, "", "why"), replied(Event::SubagentStop, 0, r#"{"decision":"block","reason":"why"}"#, "")] {
            assert_eq!(way, r#"{"decision":"block","reason":"why"}"#);
        }
        assert_eq!(replied(Event::PreCompact, 2, "", "why"), r#"{"systemMessage":"why"}"#);
    }

    #[test]
    fn the_answer_is_ascii_and_reads_back_whole() {
        let printed = replied(Event::UserPromptSubmit, 0, "\u{201c}q\u{201d} \u{1f980}", "");
        assert!(printed.is_ascii());
        assert_eq!(serde_json::from_str::<Value>(&printed).unwrap()["hookSpecificOutput"]["additionalContext"], "\u{201c}q\u{201d} \u{1f980}");
    }

    #[test]
    fn a_text_goes_where_codex_reads_it_and_is_never_plain() {
        assert_eq!(printed(Event::SessionStart, "rules")["hookSpecificOutput"], json!({ "additionalContext": "rules", "hookEventName": "SessionStart" }));
        assert_eq!(printed(Event::PostToolUse, r#"{"hookSpecificOutput":{"additionalContext":"note"}}"#)["hookSpecificOutput"]["additionalContext"], "note");
        assert_eq!(printed(Event::PreCompact, "flush"), json!({ "systemMessage": "flush" }));
        for event in [Event::Stop, Event::SubagentStop, Event::PreToolUse, Event::PostToolUse] {
            assert_eq!(printed(event, "an open list"), Value::Null, "{event}: nobody reads it in Claude Code either");
        }
    }

    #[test]
    fn only_another_command_is_a_changed_input() {
        let change = |command: &str| json!({ "hookSpecificOutput": { "updatedInput": { "command": command, "description": "[Opus] list" } } }).to_string();
        assert_eq!(printed(Event::PreToolUse, &change("ls")), Value::Null);
        assert_eq!(printed(Event::PreToolUse, &change("nice ls"))["hookSpecificOutput"], json!({ "permissionDecision": "allow", "updatedInput": { "command": "nice ls" }, "hookEventName": "PreToolUse" }));
        // A patch in the command is judged after it, and changes nothing.
        let mut said = Said::default();
        for stdout in [change("nice ls").as_str(), ""] {
            said.hear(Event::PreToolUse, &json!({ "status": 0, "stdout": stdout }));
        }
        assert!(reply(said, Event::PreToolUse, Some("ls")).contains("nice ls"));
    }

    #[test]
    fn a_failed_hook_after_a_call_is_told_to_the_person() {
        assert_eq!(replied(Event::PostToolUse, 1, "", "it crashed"), r#"{"systemMessage":"it crashed"}"#);
    }
}
