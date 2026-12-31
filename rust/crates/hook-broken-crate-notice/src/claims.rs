//! What an edit may have broken, judged with the other edits of its message (KIT-T2658). The harness writes a message to
//! the transcript only once its first edit is answered, so what that edit may have broken waits for the writer's next
//! call, and is told there when it still holds.

use hook_core::Call;
use kit_base::local_path::LocalPath;
use kit_store::subagent_transcript::{message_edits, MessageEdits};
use kit_store::tool_writes::writer_id;
use serde_json::{json, Map, Value};

use crate::{signature, unbound};

/// The claims wait by writer, whatever folder its next call runs in.
const ANY_ROOT: &str = "";

/// The edits of a claim's message; empty for a harness whose transcript never holds them.
#[derive(Default)]
pub(crate) struct Batch {
    later: Vec<Map<String, Value>>,
    others: Vec<Map<String, Value>>,
}

fn text<'a>(input: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str)
}

fn is_of(input: &Map<String, Value>, file: &str) -> bool {
    text(input, "file_path").is_some_and(|named| named.replace('\\', "/").eq_ignore_ascii_case(&file.replace('\\', "/")))
}

/// The text a call puts in its file.
fn put(input: &Map<String, Value>) -> &str {
    text(input, "new_string").or_else(|| text(input, "content")).unwrap_or("")
}

impl Batch {
    fn of(message: MessageEdits) -> Self {
        Self { later: message.later, others: message.others }
    }

    /// `now`, the text of `file`, as the message leaves it.
    pub(crate) fn left(&self, file: &str, now: String) -> String {
        self.later.iter().filter(|input| is_of(input, file)).fold(now, |now, input| match text(input, "old_string").filter(|old| !old.is_empty()) {
            Some(old) if input.get("replace_all").and_then(Value::as_bool) == Some(true) => now.replace(old, put(input)),
            Some(old) => now.replacen(old, put(input), 1),
            None => text(input, "content").map_or(now, str::to_string),
        })
    }

    /// The texts the message's other edits put in `file`.
    pub(crate) fn puts<'a>(&'a self, file: &'a str) -> impl Iterator<Item = &'a str> {
        self.others.iter().filter(move |input| is_of(input, file)).map(put)
    }

    /// The texts still to come for `file`.
    pub(crate) fn coming<'a>(&'a self, file: &'a str) -> impl Iterator<Item = &'a str> {
        self.later.iter().filter(move |input| is_of(input, file)).map(put)
    }
}

fn told(claim: &Value, batch: &Batch) -> Vec<String> {
    [signature::told(claim, batch), unbound::told(claim, batch)].into_iter().flatten().collect()
}

/// The note for what this edit, or the first edit of the writer's message before it, leaves broken.
pub(crate) fn note(call: &Call) -> Option<String> {
    let turns = tree_changes::turns_of(call);
    let slot = format!("edit-claims-{}", writer_id(call.payload.session_id(), &call.agent()).replace('|', "-"));
    let transcript = call.transcript();
    let batch = |id: &str| message_edits(&transcript, id).map(Batch::of);

    let mut texts = Vec::new();
    if let Some(claim) = turns.read(ANY_ROOT, &slot) {
        turns.clear(ANY_ROOT, &slot);
        texts = told(&claim, &batch(claim["id"].as_str().unwrap_or("")).unwrap_or_default());
    }
    let mut claim = Map::new();
    claim.extend(signature::claim(call));
    claim.extend(unbound::claim(call));
    if !claim.is_empty() {
        let id = call.payload.tool_use_id();
        claim.insert("id".to_string(), json!(id));
        claim.insert("file".to_string(), json!(text(call.payload.tool_input(), "file_path")));
        let claim = Value::Object(claim);
        let written = !id.is_empty() && LocalPath::full(&transcript).as_ref().is_some_and(LocalPath::exists);
        match batch(id) {
            None if written => turns.write(ANY_ROOT, &claim, &slot),
            found => texts.extend(told(&claim, &found.unwrap_or_default())),
        }
    }
    (!texts.is_empty()).then(|| texts.join("\n"))
}
