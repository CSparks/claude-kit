//! An Edit or Write whose check passed its time limit lands unjudged; it is recorded so the commit judges it
//! (`recordUnchecked` of hooks/lib/unchecked-writes.mjs).

use std::path::Path;

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_base::repo_fs::head_commit;
use kit_store::tool_writes::{record_predicted_write, writer_id};
use serde_json::{json, Map, Value};
use tree_changes::turns_of;

const SLOT: &str = "unchecked";

/// The repo holding `file` and the file's path in it, from the folders alone.
fn place_of(file: &str) -> Option<(String, String)> {
    let style = Style::native();
    let mut rest = vec![jspath::basename(style, file).to_string()];
    let mut dir = jspath::dirname(style, file);
    while !Path::new(&dir).exists() && jspath::dirname(style, &dir) != dir {
        rest.insert(0, jspath::basename(style, &dir).to_string());
        dir = jspath::dirname(style, &dir);
    }
    dir = jspath::realpath(&dir)?;
    while !Path::new(&jspath::join(style, &[&dir, ".git"])).exists() {
        let parent = jspath::dirname(style, &dir);
        if parent == dir {
            return None;
        }
        rest.insert(0, jspath::basename(style, &dir).to_string());
        dir = parent;
    }
    Some((dir, rest.join("/")))
}

pub fn record(call: &Call) {
    let file = call.payload.file_path();
    let Some((root, rel)) = (!file.is_empty()).then(|| place_of(file)).flatten() else { return };
    let turns = turns_of(call);
    let mut row = Map::new();
    row.insert("p".into(), Value::from(rel.clone()));
    row.insert("t".into(), json!(call.clock.now_ms));
    row.insert("a".into(), Value::from(call.payload.text("agent_type")));
    row.insert("e".into(), Value::from(Path::new(file).exists()));
    let head = head_commit(&root);
    if !head.is_empty() {
        row.insert("h".into(), Value::from(head));
    }
    turns.append_record(&root, SLOT, &Value::Object(row));
    // The file still holds what it held before the write, so the prediction a finished check leaves is made here.
    let writer = writer_id(call.payload.session_id(), &call.agent());
    let input = Value::Object(call.payload.tool_input().clone());
    record_predicted_write(&turns, &root, &rel, Path::new(file), &input, &writer, call.clock.now_ms, &call.env);
}
