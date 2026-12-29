//! What the hooks of one event say, sorted by whom it is for. Each host has its own form of telling it: [`crate::claude`] and
//! [`crate::codex`].

use hook_core::Event;
use serde_json::Value;

const REFUSED: i64 = 2;
/// How the service itself begins; a check may quote the same words further down.
const UNREAD: &str = "BLOCKED: the hook service could not read this";
/// What the service says of its own running, as opposed to a warning of a check.
const OF_THE_SERVICE: &str = "hook service: ";

/// The parts of the answers of one event; a patch of several files has several.
#[derive(Default)]
pub struct Said {
    pub refusals: Vec<String>,
    /// For the agent.
    pub context: Vec<String>,
    /// For the person.
    pub notes: Vec<String>,
    /// What reaches nobody but the debug log.
    pub unseen: Vec<String>,
    /// Why the session is to stop.
    pub stop: Option<String>,
    /// The whole input the tool is to run with.
    pub input: Option<Value>,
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
            Some(0) => {
                stderr.lines().filter(|line| line.starts_with(OF_THE_SERVICE)).for_each(|line| keep(&mut self.notes, line));
                keep(&mut self.unseen, stderr);
            }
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
        } else if document.is_null() {
            keep(&mut self.unseen, stdout);
        }
        if output["updatedInput"].is_object() {
            self.input = Some(output["updatedInput"].clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn heard(event: Event, answer: Value) -> Said {
        let mut said = Said::default();
        said.hear(event, &answer);
        said
    }

    #[test]
    fn an_answer_that_judged_nothing_refuses_a_call_and_lets_a_turn_end() {
        let unread = "\nBLOCKED: the hook service could not read this Stop event, so no check judged it (check-id hook-input): x.\n";
        for answer in [json!({}), json!({ "status": "0" }), json!({ "status": 0, "stdout": "{\"hookSpecificOutput\":" }), json!({ "status": 2, "stderr": unread })] {
            assert!(heard(Event::PreToolUse, answer.clone()).refusals[0].starts_with("BLOCKED: no check judged this call (check-id hook-service): "), "{answer}");
            let stop = heard(Event::Stop, answer);
            assert!(stop.refusals.is_empty() && stop.notes[0].contains("no hook of this Stop event ran, and it went on"));
        }
    }

    #[test]
    fn a_warning_of_a_check_that_passed_reaches_the_log_alone_and_one_of_the_service_the_person_too() {
        let said = heard(Event::PostToolUse, json!({ "status": 0, "stdout": "", "stderr": "a warning\nhook service: slow" }));
        assert_eq!((said.notes, said.unseen, said.context.len()), (vec!["hook service: slow".to_string()], vec!["a warning\nhook service: slow".to_string()], 0));
    }
}
