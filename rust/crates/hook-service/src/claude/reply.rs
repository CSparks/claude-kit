//! What Claude Code is told of an event, as it reads the output of a command hook.

use hook_core::Event;
use kit_base::jstext;
use serde_json::{Map, Value};

use crate::said::Said;

/// Those with no refusal: the text of one goes to the person and the agent.
const NOT_REFUSED: [Event; 2] = [Event::SessionStart, Event::SubagentStart];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Printed {
    pub stdout: String,
    /// Of a program that ends well this reaches the debug log alone.
    pub stderr: String,
}

fn printed(document: Map<String, Value>) -> String {
    if document.is_empty() { String::new() } else { jstext::to_json(&Value::from(document)) }
}

fn with_output(event: Event, mut output: Map<String, Value>, document: &mut Map<String, Value>) {
    if !output.is_empty() {
        output.insert("hookEventName".into(), event.name().into());
        document.insert("hookSpecificOutput".into(), output.into());
    }
}

/// `text` for the agent and nothing else.
pub fn context(event: Event, text: &str) -> Printed {
    let mut document = Map::new();
    with_output(event, Map::from_iter([("additionalContext".to_string(), Value::from(text))]), &mut document);
    Printed { stdout: printed(document), stderr: String::new() }
}

pub fn reply(mut said: Said, event: Event) -> Printed {
    if !event.carries_context() {
        // A Stop would take a text for the agent as a reason to go on.
        said.unseen.append(&mut said.context);
    }
    if NOT_REFUSED.contains(&event) {
        let refusals = std::mem::take(&mut said.refusals);
        said.context.extend(refusals.iter().cloned());
        said.notes.extend(refusals);
    }
    let (mut document, mut output) = (Map::new(), Map::new());
    if event == Event::PreToolUse {
        said.refusals.extend(said.stop.take());
    }
    if said.refusals.is_empty() {
        if let Some(input) = said.input.filter(|_| event == Event::PreToolUse) {
            output.insert("updatedInput".into(), input);
        }
    } else if event == Event::PreToolUse {
        // The reason of a refused call is all the agent reads of it.
        said.refusals.append(&mut said.context);
        output.insert("permissionDecision".into(), "deny".into());
        output.insert("permissionDecisionReason".into(), said.refusals.join("\n").into());
    } else {
        document.insert("decision".into(), "block".into());
        document.insert("reason".into(), said.refusals.join("\n").into());
    }
    if !said.context.is_empty() {
        output.insert("additionalContext".into(), said.context.join("\n").into());
    }
    with_output(event, output, &mut document);
    if !said.notes.is_empty() {
        document.insert("systemMessage".into(), said.notes.join("\n").into());
    }
    if let Some(why) = said.stop {
        document.insert("continue".into(), false.into());
        document.insert("stopReason".into(), why.into());
    }
    Printed { stdout: printed(document), stderr: said.unseen.join("\n") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn replied(event: Event, status: i64, stdout: &str, stderr: &str) -> Value {
        let mut said = Said::default();
        said.hear(event, &json!({ "status": status, "stdout": stdout, "stderr": stderr }));
        let text = reply(said, event).stdout;
        if text.is_empty() { Value::Null } else { serde_json::from_str(&text).unwrap() }
    }

    #[test]
    fn every_way_to_refuse_a_call_denies_it_with_the_reason() {
        let denied = |reason: &str| json!({ "hookSpecificOutput": { "permissionDecision": "deny", "permissionDecisionReason": reason, "hookEventName": "PreToolUse" } });
        for (status, stdout, stderr) in [
            (2, "", "why"),
            (0, r#"{"hookSpecificOutput":{"permissionDecision":"ask","permissionDecisionReason":"why","updatedInput":{"command":"x"}}}"#, ""),
            (0, r#"{"continue":false,"stopReason":"why"}"#, ""),
        ] {
            assert_eq!(replied(Event::PreToolUse, status, stdout, stderr), denied("why"));
        }
        let with_context = r#"{"hookSpecificOutput":{"permissionDecision":"deny","permissionDecisionReason":"why","additionalContext":"and this"}}"#;
        assert_eq!(replied(Event::PreToolUse, 0, with_context, ""), denied("why\nand this"));
    }

    #[test]
    fn a_changed_input_is_passed_whole() {
        let input = json!({ "command": "ls", "description": "[Opus] list", "run_in_background": true });
        let answer = json!({ "hookSpecificOutput": { "updatedInput": input } }).to_string();
        assert_eq!(replied(Event::PreToolUse, 0, &answer, ""), json!({ "hookSpecificOutput": { "updatedInput": input, "hookEventName": "PreToolUse" } }));
    }

    #[test]
    fn an_end_of_turn_is_blocked_by_a_refusal_and_by_no_other_text() {
        for event in [Event::Stop, Event::SubagentStop, Event::PreCompact] {
            assert_eq!(replied(event, 2, "", "why"), json!({ "decision": "block", "reason": "why" }));
            assert_eq!(replied(event, 0, r#"{"hookSpecificOutput":{"additionalContext":"a list"}}"#, "a warning"), Value::Null);
        }
        assert_eq!(replied(Event::PreCompact, 0, "flush", ""), json!({ "systemMessage": "flush" }));
        assert_eq!(replied(Event::Stop, 0, r#"{"continue":false,"stopReason":"why"}"#, ""), json!({ "continue": false, "stopReason": "why" }));
    }

    #[test]
    fn a_start_cannot_be_refused_so_both_hear_why() {
        let said = replied(Event::SessionStart, 2, "", "why");
        assert_eq!((said["systemMessage"].as_str(), said["hookSpecificOutput"]["additionalContext"].as_str(), said["decision"].as_str()), (Some("why"), Some("why"), None));
    }
}
