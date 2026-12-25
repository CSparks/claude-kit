//! One outcome from those of every check of an event (hooks/lib/shared-run/merge.mjs).
//!
//! Any refusal: status 2, and `stderr`, the only text the agent reads then, holds every refusal in order and after them the
//! context the other checks gave. No refusal: the JSON documents become one, contexts and user messages joined in order,
//! each argument a check changed changed once. A crash gives its status only when no document would be lost with it.
//!
//! The JavaScript merges shell checks alone, whose plain output reaches no agent. At SessionStart and UserPromptSubmit it
//! does, so there a plain text beside a document joins the context, as `mergeStdout` of hooks/lib/riders.mjs has it.

use kit_base::{jsjson, jstext};
use serde_json::{Map, Value};

use crate::outcome::{Outcome, CRASHED, PASSED, REFUSED};
use crate::payload::Event;

/// What one check of the event ended with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// The script's name without `.mjs`.
    pub hook: String,
    /// It ran after another check (see [`crate::riders`]), so its plain output counts as context on a refusal.
    pub rider: bool,
    pub outcome: Outcome,
}

type Document = Map<String, Value>;

fn document_of(text: &str) -> Option<Document> {
    match jsjson::parse(text) {
        Ok(Value::Object(document)) => Some(document),
        _ => None,
    }
}

fn text_at<'a>(document: &'a Document, key: &str) -> &'a str {
    document.get(key).and_then(Value::as_str).unwrap_or("")
}

fn output_of(document: &Document) -> Option<&Document> {
    document.get("hookSpecificOutput").and_then(Value::as_object)
}

/// Texts one after another, each on its own lines; one alone is unchanged.
fn join_texts<'a>(texts: impl IntoIterator<Item = &'a str>) -> String {
    let present: Vec<&str> = texts.into_iter().filter(|text| !jstext::trim(text).is_empty()).collect();
    let mut joined = String::new();
    for (i, text) in present.iter().enumerate() {
        joined.push_str(text);
        if i + 1 < present.len() && !text.ends_with('\n') {
            joined.push('\n');
        }
    }
    joined
}

fn joined<'a>(values: impl IntoIterator<Item = &'a str>) -> String {
    values.into_iter().filter(|value| !value.is_empty()).collect::<Vec<_>>().join("\n")
}

fn changed_input(outputs: &[&Document], input: &Document) -> Option<Document> {
    let updates: Vec<&Document> = outputs.iter().filter_map(|output| output.get("updatedInput")?.as_object()).collect();
    if updates.is_empty() {
        return None;
    }
    let mut merged = input.clone();
    for (key, value) in updates.into_iter().flatten().filter(|(key, value)| input.get(*key) != Some(*value)) {
        merged.insert(key.clone(), value.clone());
    }
    Some(merged)
}

fn join_documents(documents: &[Document], input: &Document) -> String {
    let mut merged: Document = documents.iter().flatten().map(|(key, value)| (key.clone(), value.clone())).collect();
    let message = joined(documents.iter().map(|document| text_at(document, "systemMessage")));
    if !message.is_empty() {
        merged.insert("systemMessage".into(), Value::from(message));
    }
    let outputs: Vec<&Document> = documents.iter().filter_map(output_of).collect();
    if !outputs.is_empty() {
        let mut output: Document = outputs.iter().flat_map(|output| output.iter()).map(|(key, value)| (key.clone(), value.clone())).collect();
        if let Some(changed) = changed_input(&outputs, input) {
            output.insert("updatedInput".into(), Value::Object(changed));
        }
        let context = joined(outputs.iter().map(|output| text_at(output, "additionalContext")));
        if !context.is_empty() {
            output.insert("additionalContext".into(), Value::from(context));
        }
        merged.insert("hookSpecificOutput".into(), Value::Object(output));
    }
    jstext::to_json(&Value::Object(merged))
}

fn context_of(event: Event, row: &Row) -> String {
    match document_of(&row.outcome.stdout) {
        Some(document) => {
            let output = output_of(&document).map_or("", |output| text_at(output, "additionalContext"));
            joined([text_at(&document, "systemMessage"), output])
        }
        None if row.rider || event.plain_text_is_context() => jstext::trim(&row.outcome.stdout).to_string(),
        None => String::new(),
    }
}

fn as_context(event: Event, text: &str) -> Document {
    let mut output = Map::new();
    output.insert("hookEventName".into(), Value::from(event.name()));
    output.insert("additionalContext".into(), Value::from(jstext::trim(text)));
    Map::from_iter([("hookSpecificOutput".to_string(), Value::Object(output))])
}

/// Context of the service itself, for an event that carries it.
pub fn context(event: Event, text: &str) -> Row {
    Row { outcome: Outcome { stdout: jstext::to_json(&Value::Object(as_context(event, text))), ..Outcome::default() }, ..Row::default() }
}

/// A text of the service itself: context where the event carries it, a line of its own for the transcript elsewhere.
pub fn notice(event: Event, text: &str) -> Row {
    let text = format!("hook service: {text}\n");
    match event.carries_context() {
        true => context(event, &text),
        false => Row { outcome: Outcome { stderr: text, ..Outcome::default() }, ..Row::default() },
    }
}

/// `rows` in the order their texts are read; `input` is the call's `tool_input`.
pub fn merge(event: Event, rows: &[Row], input: &Document) -> Outcome {
    let of = |wanted: fn(i32) -> bool| rows.iter().filter(move |row| wanted(row.outcome.status));
    let refused = || of(|status| status == REFUSED);
    let passed = || of(|status| status == PASSED);
    let crashed = || of(|status| status != REFUSED && status != PASSED);

    if refused().next().is_some() {
        let contexts: Vec<String> = passed().map(|row| context_of(event, row)).collect();
        let kept = passed().flat_map(|row| {
            let plain = if document_of(&row.outcome.stdout).is_some() { "" } else { row.outcome.stdout.as_str() };
            [row.outcome.stderr.as_str(), plain]
        });
        return Outcome {
            status: REFUSED,
            stderr: join_texts(refused().map(|row| row.outcome.stderr.as_str()).chain(contexts.iter().map(String::as_str))),
            stdout: join_texts(kept.chain(crashed().map(|row| row.outcome.stderr.as_str()))),
        };
    }

    let is_plain = |row: &&Row| document_of(&row.outcome.stdout).is_none();
    let said = join_texts(rows.iter().map(|row| row.outcome.stderr.as_str()));
    let plain = join_texts(passed().filter(is_plain).chain(crashed()).map(|row| row.outcome.stdout.as_str()));
    let mut answers = passed().filter(|row| !is_plain(row));
    let Some(first) = answers.next() else {
        return Outcome { status: crashed().next().map_or(PASSED, |row| row.outcome.status.max(CRASHED)), stdout: plain, stderr: said };
    };
    if event.plain_text_is_context() {
        let documents: Vec<Document> = passed()
            .filter(|row| !jstext::trim(&row.outcome.stdout).is_empty())
            .map(|row| document_of(&row.outcome.stdout).unwrap_or_else(|| as_context(event, &row.outcome.stdout)))
            .collect();
        let stdout = if documents.len() == 1 { first.outcome.stdout.clone() } else { join_documents(&documents, input) };
        return Outcome { status: PASSED, stdout, stderr: said };
    }
    let stdout = if answers.next().is_none() {
        first.outcome.stdout.clone()
    } else {
        let documents: Vec<Document> = passed().filter_map(|row| document_of(&row.outcome.stdout)).collect();
        join_documents(&documents, input)
    };
    Outcome { status: PASSED, stdout, stderr: join_texts([said.as_str(), plain.as_str()]) }
}
