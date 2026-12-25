//! What Codex is told of an event. Codex takes an answer it cannot read, or one with a field it does not support, as a failed
//! hook and goes on with the call, so nothing the hooks print is passed on: the answer is JSON of the few fields Codex knows, or
//! nothing. The program ends with 0 when it refuses too, for a PowerShell between it and Codex can make another code of a 2;
//! and the JSON is plain ASCII, for that shell reads and writes the text again. Who hears which part is as in
//! `hooks/service-module/answer.js`.

use hook_core::Event;
use kit_base::jstext;
use serde_json::{json, Map, Value};

const REFUSED: i64 = 2;
/// How the service itself begins; a check may quote the same words further down.
const UNREAD: &str = "BLOCKED: the hook service could not read this";
/// What the service says of its own running, as opposed to a warning of a check.
const OF_THE_SERVICE: &str = "hook service: ";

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

/// The parts of the answers of one event; a patch of several files has several.
#[derive(Default)]
pub struct Said {
    pub refusals: Vec<String>,
    /// For the agent.
    pub context: Vec<String>,
    /// For the person.
    pub notes: Vec<String>,
    stop: Option<String>,
    command: Option<String>,
}

fn keep(texts: &mut Vec<String>, text: &str) {
    let text = text.trim();
    if !text.is_empty() && !texts.iter().any(|kept| kept == text) {
        texts.push(text.to_string());
    }
}

fn first<'a>(texts: impl IntoIterator<Item = &'a Value>, other: &'a str) -> &'a str {
    texts.into_iter().filter_map(Value::as_str).find(|text| !text.trim().is_empty()).unwrap_or(other)
}

impl Said {
    /// Nothing judged the event. A call is refused then; any other event goes on.
    pub fn unanswered(&mut self, event: Event, why: &str) {
        if event == Event::PreToolUse {
            let text = format!("BLOCKED: no check judged this call (check-id hook-service): {why}.\nTry once more; if it repeats, report it to the coordinator.");
            keep(&mut self.refusals, &text);
        } else {
            keep(&mut self.notes, &format!("hook service: no hook of this {event} event ran, and it went on: {why}"));
        }
    }

    /// Adds the answer `{ status, stdout, stderr, notice? }` of one event.
    pub fn hear(&mut self, event: Event, answer: &Value) {
        let text = |key: &str| answer[key].as_str().unwrap_or("").trim();
        let (stdout, stderr) = (text("stdout"), text("stderr"));
        // A program of its own runs for each event, so a notice comes where it is read, not with every call.
        if event.plain_text_is_context() {
            keep(&mut self.notes, text("notice"));
            keep(&mut self.context, text("notice"));
        }
        match answer["status"].as_i64() {
            Some(0) => stderr.lines().filter(|line| line.starts_with(OF_THE_SERVICE)).for_each(|line| keep(&mut self.notes, line)),
            Some(REFUSED) if stderr.starts_with(UNREAD) => return self.unanswered(event, stderr),
            Some(REFUSED) => return keep(&mut self.refusals, if stderr.is_empty() { "BLOCKED: a check refused this and gave no reason." } else { stderr }),
            Some(_) => keep(&mut self.notes, stderr),
            None => return self.unanswered(event, "the hook run gave no status"),
        }
        let document = if stdout.starts_with('{') { serde_json::from_str(stdout) } else { Ok(Value::Null) };
        let document = match document {
            Ok(document) => document,
            Err(error) => return self.unanswered(event, &format!("the answer of the hooks cannot be read: {error}")),
        };
        let output = &document["hookSpecificOutput"];
        if document["decision"] == "block" || output["permissionDecision"] == "deny" || output["permissionDecision"] == "ask" {
            keep(&mut self.refusals, first([&output["permissionDecisionReason"], &document["reason"]], "BLOCKED: a check refused this."));
        }
        if document["continue"] == false {
            self.stop = Some(first([&document["stopReason"]], "a check stopped the session").to_string());
        }
        keep(&mut self.notes, first([&document["systemMessage"]], ""));
        keep(&mut self.context, first([&output["additionalContext"]], ""));
        if document.is_null() && event.plain_text_is_context() {
            keep(&mut self.context, stdout);
        } else if document.is_null() && event == Event::PreCompact {
            keep(&mut self.notes, stdout);
        }
        if let Some(command) = output["updatedInput"]["command"].as_str() {
            self.command = Some(command.to_string());
        }
    }

    /// What the program prints. `command` is that of a shell call: only another command is a change Codex can make.
    pub fn reply(mut self, event: Event, command: Option<&str>) -> String {
        if event == Event::PreToolUse {
            self.refusals.extend(self.stop.take());
        }
        if NOT_REFUSED.contains(&event) {
            let refusals = std::mem::take(&mut self.refusals);
            self.context.extend(refusals.iter().cloned());
            self.notes.extend(refusals);
        }
        let mut document = Map::new();
        let mut output = Map::new();
        let refusal = self.refusals.join("\n");
        if !refusal.is_empty() && event == Event::PreToolUse {
            output.insert("permissionDecision".into(), "deny".into());
            output.insert("permissionDecisionReason".into(), refusal.into());
            self.command = None;
        } else if !refusal.is_empty() {
            document.insert("decision".into(), "block".into());
            document.insert("reason".into(), refusal.into());
        }
        if event.carries_context() && !self.context.is_empty() {
            output.insert("additionalContext".into(), self.context.join("\n").into());
        }
        if let Some(changed) = self.command.filter(|changed| event == Event::PreToolUse && command.is_some_and(|command| command != changed)) {
            // For Codex this is the form of a change and no approval: that is asked for apart.
            output.insert("permissionDecision".into(), "allow".into());
            output.insert("updatedInput".into(), json!({ "command": changed }));
        }
        if !output.is_empty() {
            output.insert("hookEventName".into(), event.name().into());
            document.insert("hookSpecificOutput".into(), output.into());
        }
        if !self.notes.is_empty() {
            document.insert("systemMessage".into(), self.notes.join("\n").into());
        }
        if let Some(why) = self.stop {
            document.insert("continue".into(), false.into());
            document.insert("stopReason".into(), why.into());
        }
        if document.is_empty() { String::new() } else { ascii(&jstext::to_json(&document.into())) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replied(event: Event, status: i64, stdout: &str, stderr: &str) -> String {
        let mut said = Said::default();
        said.hear(event, &json!({ "status": status, "stdout": stdout, "stderr": stderr }));
        said.reply(event, Some("ls"))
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

    /// As `answer.js` does for Claude Code.
    #[test]
    fn a_call_whose_answer_is_broken_is_refused() {
        for answer in [json!({}), json!({ "status": "0" }), json!({ "status": 0, "stdout": "{\"hookSpecificOutput\":" })] {
            let mut said = Said::default();
            said.hear(Event::PreToolUse, &answer);
            assert!(said.reply(Event::PreToolUse, None).contains("\"deny\""), "{answer}");
            let mut said = Said::default();
            said.hear(Event::Stop, &answer);
            assert!(said.reply(Event::Stop, None).starts_with("{\"systemMessage\":"), "{answer}: a turn still ends");
        }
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
        assert!(said.reply(Event::PreToolUse, Some("ls")).contains("nice ls"));
    }

    #[test]
    fn a_call_nothing_judged_is_refused_and_a_turn_still_ends() {
        let unread = "\nBLOCKED: the hook service could not read this Stop event, so no check judged it (check-id hook-input): x.\n";
        assert!(replied(Event::PreToolUse, 2, "", unread).contains("\"deny\""));
        assert!(replied(Event::Stop, 2, "", unread).starts_with("{\"systemMessage\":"));
        assert_eq!(replied(Event::PostToolUse, 1, "", "it crashed"), r#"{"systemMessage":"it crashed"}"#);
    }
}
