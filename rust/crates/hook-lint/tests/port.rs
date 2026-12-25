#[path = "../../hook-edit-rules/tests/compare/mod.rs"]
mod compare;

use compare::{both, on_file};
use hook_core::testing::{TempDir, TestCall};
use hook_core::Budget;
use hook_lint::{rust_edition, CHECK};
use hook_parity::Side;
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("repo/app.ts", "export const a = 1;\n");
    side.write("repo/package-lock.json", "{}");
    side.write("repo/node_modules/x/y.js", "var a = 1;\n");
    side.write("repo/ws/Cargo.toml", "[package]\nname = \"ws\"\nedition = \"2018\"\n");
    side.write("repo/ws/src/lib.rs", "pub  fn a( ) {}\n");
}

#[test]
fn one_linter_cases_answer_as_the_hook_does() {
    for file in ["app.ts", "package-lock.json", "node_modules/x/y.js", "ws/src/lib.rs", "absent.py"] {
        let event = |side: &Side| on_file(side, "PostToolUse", "Write", file, json!({ "content": "x" }));
        let compared = both(CHECK, seed, &[&event as &dyn Fn(&Side) -> Value]);
        assert_eq!(compared.differs, None, "{file}");
    }
}

/// With the machine's own toolchain: one program, and what it found.
#[test]
fn an_unformatted_rust_file_is_reported_within_one_program() {
    let temp = TempDir::new("lint-rust");
    temp.write("Cargo.toml", "[package]\nname = \"a\"\nedition = \"2021\"\n");
    let file = temp.write("src/lib.rs", "pub  fn a( ) {}\n");
    let mut call = TestCall::new(json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "tool_input": { "file_path": file } }));
    for (name, value) in std::env::vars() {
        call = call.env(&name, &value);
    }
    let call = call.env("HOME", &std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap());
    let answer = call.assert_within(CHECK, CHECK.budget()).unwrap();
    assert!(answer.notes.contains("Diff in"), "{}", answer.notes);
}

#[test]
fn the_edition_follows_the_workspace() {
    let temp = TempDir::new("edition");
    temp.write("Cargo.toml", "[workspace]\n[workspace.package]\nedition = \"2024\"\n");
    temp.write("a/Cargo.toml", "[package]\nedition.workspace = true\n[dependencies]\nedition = \"9999\"\n");
    assert_eq!(rust_edition(&temp.write("a/src/deep/m.rs", "")), "2024");
}

#[test]
fn a_climb_out_of_a_vendored_folder_is_linted() {
    let temp = TempDir::new("lint-climb");
    temp.write("node_modules/x.py", "x");
    temp.write("a.py", "x");
    for (file, linted) in [("node_modules/../a.py", true), ("node_modules/x.py", false)] {
        let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "tool_input": { "file_path": temp.path(file) } });
        let call = TestCall::new(payload).env("PATH", &temp.path("nothing")).env("HOME", &temp.path("home")).env("USERPROFILE", &temp.path("home"));
        assert_eq!(call.run(CHECK).unwrap().notes.contains("ruff not available"), linted, "{file}");
    }
}

#[test]
fn another_language_leaves_at_once_and_a_missing_linter_starts_nothing() {
    let temp = TempDir::new("lint");
    for name in ["a.md", "a.rs", "a.py"] {
        let file = temp.write(name, "x");
        let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "tool_input": { "file_path": file } });
        let call = TestCall::new(payload).env("PATH", &temp.path("nothing")).env("HOME", &temp.path("home")).env("USERPROFILE", &temp.path("home"));
        call.assert_within(CHECK, Budget { starts: 0, ..CHECK.budget() }).unwrap();
    }
}
