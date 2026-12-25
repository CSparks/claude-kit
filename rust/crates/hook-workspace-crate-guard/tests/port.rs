#[path = "../../hook-edit-rules/tests/compare/mod.rs"]
mod compare;

use compare::{both, on_file};
use hook_core::testing::{TempDir, TestCall};
use hook_core::Check;
use hook_parity::Side;
use hook_workspace_crate_guard::CHECK;
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("repo/Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/out\"]\n");
    for name in ["bare", "out", "whole"] {
        side.write(&format!("repo/crates/{name}/Cargo.toml"), "[package]\nname = \"x\"\n");
    }
    side.write("repo/crates/whole/src/lib.rs", "");
}

#[test]
fn a_crate_left_with_no_target_is_reported_as_the_hook_reports_it() {
    for (file, warns) in [("crates/bare/src/other.rs", true), ("crates/out/src/a.rs", false), ("crates/whole/src/a.rs", false), ("notes.txt", false)] {
        let event = |side: &Side| on_file(side, "PostToolUse", "Write", file, json!({ "content": "x" }));
        let compared = both(CHECK, seed, &[&event as &dyn Fn(&Side) -> Value]);
        assert_eq!(compared.differs, None, "{file}");
        assert_eq!(compared.javascript.stdout.contains("no src/lib.rs"), warns, "{file}");
    }
}

/// A deliberate difference: after the manifest itself the target is the next call, and the advice says so.
#[test]
fn the_manifest_write_asks_for_the_target_next_and_starts_nothing() {
    let temp = TempDir::new("crate-guard");
    temp.write("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
    let manifest = temp.write("crates/new/Cargo.toml", "[package]\nname = \"new\"\n");
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "tool_input": { "file_path": manifest } });
    let answer = TestCall::new(payload).assert_within(&hook_workspace_crate_guard::WorkspaceCrateGuard, CHECK.budget()).unwrap();
    assert!(answer.context.unwrap().contains("as the next call"));
}
