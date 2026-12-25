#[path = "../../hook-edit-rules/tests/compare/mod.rs"]
mod compare;

use compare::{both, on_file};
use hook_core::testing::{TempDir, TestCall};
use hook_ingest_data::CHECK;
use hook_parity::Side;
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("repo/.ai/notes/KIT-N1.md", "no frontmatter\n");
    side.write("repo/a.js", "x();\n");
}

#[test]
fn a_store_edit_answers_as_the_hook_does() {
    for file in [".ai/notes/KIT-N1.md", "a.js"] {
        let event = |side: &Side| on_file(side, "PostToolUse", "Edit", file, json!({ "old_string": "a", "new_string": "b" }));
        let compared = both(CHECK, seed, &[&event as &dyn Fn(&Side) -> Value]);
        assert_eq!(compared.differs, None, "{file}");
        assert_eq!(compared.javascript.status, 0);
    }
}

#[test]
fn a_store_file_starts_the_javascript_once_and_it_ends_well() {
    let side = Side::new("rs");
    seed(&side);
    let file = format!("{}/.ai/notes/KIT-N1.md", side.repo);
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Edit", "tool_input": { "file_path": file } });
    let mut call = TestCall::new(payload).cwd(&side.repo).kit_root(&hook_parity::kit_root());
    for (name, value) in side.env.iter() {
        call = call.env(name, value);
    }
    let call = call.build();
    assert!(!CHECK.run(&call).unwrap().is_refusal());
    assert_eq!(call.env.starts(), 1);
    assert!(!call.time_is_up());
}

#[test]
fn a_file_outside_every_store_starts_nothing() {
    let temp = TempDir::new("ingest");
    temp.write(".ai/config.yml", "");
    for file in [temp.write("src/a.js", "x"), temp.write("docs/.ai.md", "x")] {
        let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Edit", "tool_input": { "file_path": file } });
        TestCall::new(payload).assert_within(CHECK, CHECK.budget()).unwrap();
    }
}
