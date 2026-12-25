//! The port against the file half of hooks/legacy-freeze-gate.mjs.

use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Budget};
use hook_legacy_freeze_gate::CHECK;
use hook_parity::{Pair, Side};
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("repo/.ai/config.yml", "legacy_dir: legacy\n");
    side.write("repo/legacy/old.mjs", "export const o = 1;\n");
    side.write("repo/src/a.mjs", "// head\nexport const a = 1;\n");
}

#[test]
fn the_port_answers_as_the_hook_does() {
    let cases: [(&str, &str, Value, i32); 10] = [
        ("Write", "legacy/old.mjs", json!({ "content": "x" }), 2),
        ("Write", "legacy/new.mjs", json!({ "content": "x" }), 2),
        ("Write", "src/b.mjs", json!({ "content": "import { o } from '../legacy/old.mjs';\n" }), 2),
        ("Edit", "src/a.mjs", json!({ "old_string": "export const a = 1;", "new_string": "export const a = require('../legacy/old.mjs');" }), 2),
        ("Write", "Cargo.toml", json!({ "content": "[workspace]\nmembers = [\n  \"legacy/thing\",\n]\n" }), 2),
        ("Write", "Cargo.toml", json!({ "content": "[workspace]\nexclude = [\"legacy/thing\"]\n" }), 0),
        ("Write", "package.json", json!({ "content": "{\n  \"scripts\": {\n    \"old\": \"node legacy/old.mjs\"\n  }\n}\n" }), 2),
        ("Write", "package.json", json!({ "content": "{\n  \"description\": \"see legacy/old.mjs\"\n}\n" }), 0),
        ("Write", "src/lib.rs", json!({ "content": "#[path = \"../legacy/old.rs\"]\nmod old;\n" }), 2),
        ("Write", "src/c.mjs", json!({ "content": "const legacyDefaults = 1;\n" }), 0),
    ];
    let pair = Pair::new(seed);
    for (tool, rel, input, status) in cases {
        let report = pair.compare(CHECK, |side| {
            let mut input = input.clone();
            input["file_path"] = json!(format!("{}/{rel}", side.repo));
            json!({ "hook_event_name": "PreToolUse", "session_id": "S1", "cwd": side.repo, "tool_name": tool, "tool_input": input })
        });
        assert_eq!(report.javascript.status, status, "{tool} {rel}: {}", report.javascript.stderr);
        report.assert_passes();
    }
}

#[test]
fn an_edit_in_a_repo_without_the_folder_passes_without_a_program() {
    let dir = TempDir::new("legacy-gate");
    dir.write(".ai/config.yml", "");
    let file = dir.write("src/a.mjs", "x");
    let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Write", "tool_input": { "file_path": file, "content": "y" } }))
        .cwd(&dir.path(""));
    assert_eq!(call.assert_within(CHECK, Budget::ORDINARY).expect("runs"), Answer::pass());
}
