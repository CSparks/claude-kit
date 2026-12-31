//! A line that names an item its file neither declares nor imports is told at the edit (KIT-T2653).

use hook_broken_crate_notice::unbound::unbound;
use hook_broken_crate_notice::CHECK;
use hook_core::testing::{TempDir, TestCall};
use serde_json::json;

fn found(put: &str, rest: &str) -> Vec<String> {
    unbound("", put, &format!("{rest}\n{put}\n"))
}

#[test]
fn a_constant_or_a_type_without_its_import_is_named() {
    assert_eq!(found("fn far() -> f32 { 2.0 * ZONE_CELL_SIZE }", "use crate::zone::Zone;"), ["ZONE_CELL_SIZE"]);
    assert_eq!(found("fn near(zone: &Zone) -> Cell { Cell::new(zone) }", "use crate::zone::Zone;"), ["Cell"]);
    assert_eq!(found("fn far() -> f32 { ZONE_CELL_SIZE }", "mod tests {\n use super::*;\n}"), ["ZONE_CELL_SIZE"], "a glob of an inline module");
}

#[test]
fn a_name_the_file_has_is_not() {
    let put = "fn far() -> f32 { 2.0 * ZONE_CELL_SIZE }";
    for rest in [
        "use crate::zone::{Zone, ZONE_CELL_SIZE};",
        "use crate::zone::SIZE as ZONE_CELL_SIZE;",
        "const ZONE_CELL_SIZE: f32 = 4.0;",
        "use crate::zone::*;",
        "constant!(ZONE_CELL_SIZE, 4.0);",
        "include!(\"zone.rs\");",
        "macro_rules! sizes { ($name:ident) => { const $name: f32 = 1.0; } }\nsizes!(OTHER, ZONE_CELL_SIZE);",
    ] {
        assert!(found(put, rest).is_empty(), "{rest}");
    }
    for put in [
        "fn far() -> f32 { zone::ZONE_CELL_SIZE }",
        "// ZONE_CELL_SIZE\nconst TEXT: &str = \"ZONE_CELL_SIZE\";",
        "enum Kind {\n    Small,\n    HUGE,\n    Wide(Vec<String>),\n}",
        "fn both<Key: Ord, Value>(key: Key, value: &Value) -> Option<Value> { None }",
        "impl<Item> Held for Box<Item> {}\ntrait Held {}",
        "fn all() -> impl Iterator<Item = u8> { [1].into_iter() }",
        "mod inner {\n    const A: f32 = ZONE_CELL_SIZE;\n}",
    ] {
        assert!(found(put, "").is_empty(), "{put}: {:?}", found(put, ""));
    }
}

#[test]
fn a_name_that_stood_there_is_not_told_again() {
    let now = "fn far() -> f32 { 3.0 * ZONE_CELL_SIZE }\n";
    assert!(unbound("2.0 * ZONE_CELL_SIZE", "3.0 * ZONE_CELL_SIZE", now).is_empty());
}

/// The answer to an edit that put `new` in, whose message holds the edits in `sent`.
fn told(new: &str, sent: &[&str]) -> String {
    let dir = TempDir::new("unbound");
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    dir.write("repo/.git/objects/x", "");
    dir.write("repo/.git/refs/x", "");
    dir.write("repo/.ai/config.yml", "\n");
    dir.write("repo/src/spot.rs", &format!("{new}\n"));
    let file = dir.path("repo/src/spot.rs");
    let rows = sent.iter().enumerate().map(|(at, text)| {
        let input = json!({ "file_path": file, "old_string": "old", "new_string": text });
        json!({ "type": "assistant", "message": { "id": "M1", "content": [{ "type": "tool_use", "id": format!("T{at}"), "name": "Edit", "input": input }] } }).to_string()
    });
    dir.write("session.jsonl", &format!("{}\n", rows.collect::<Vec<_>>().join("\n")));
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Edit", "session_id": "S1", "tool_use_id": "T0",
        "transcript_path": dir.path("session.jsonl"), "tool_input": { "file_path": file, "old_string": "old", "new_string": new } });
    let call = TestCall::new(payload).cwd(&dir.path("repo")).env("CLAUDE_KIT_TURN_STATE", &dir.path("state")).build();
    CHECK.run(&call).unwrap().context.unwrap_or_default()
}

#[test]
fn an_import_later_in_the_message_answers_it() {
    let line = "fn far() -> f32 { ZONE_CELL_SIZE }";
    assert!(told(line, &[line]).contains("now names ZONE_CELL_SIZE"));
    assert_eq!(told(line, &[line, "use crate::zone::ZONE_CELL_SIZE;"]), "");
}
