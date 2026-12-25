#[path = "../../hook-edit-rules/tests/compare/mod.rs"]
mod compare;

use compare::both;
use hook_core::testing::TestCall;
use hook_core::Check;
use hook_parity::Side;
use hook_plan_notice::CHECK;
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("repo/.gitmodules", "[submodule \"rapid-game\"]\n\tpath = rapid-game\n");
    side.write("repo/rapid-game/docs/CRATES.md", "# Crates\n\n| Crate | What it is |\n| --- | --- |\n| `rg-landform` | Rings. |\n");
}

fn write(file: String) -> Value {
    json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "tool_input": { "file_path": file } })
}

#[test]
fn a_first_plan_is_told_once_as_the_hook_tells_it() {
    let plan = |side: &Side| write(format!("{}/home/.claude/plans/ring.md", side.dir));
    let elsewhere = |side: &Side| write(format!("{}/notes.md", side.repo));
    let once = both(CHECK, seed, &[&plan]);
    assert_eq!(once.differs, None);
    assert!(once.javascript.stdout.contains("PLAN NOTICE"), "{}{}", once.javascript.stdout, once.javascript.stderr);
    for events in [[&plan as &dyn Fn(&Side) -> Value, &plan], [&elsewhere, &elsewhere]] {
        let compared = both(CHECK, seed, &events);
        assert_eq!(compared.differs, None);
        assert_eq!(compared.javascript.stdout, "");
    }
}

#[test]
fn a_file_that_is_no_plan_leaves_at_once() {
    let call = TestCall::new(write("/repo/src/a.rs".to_string())).cwd("/repo").env("HOME", "/home/x").env("USERPROFILE", "C:\\Users\\x");
    assert_eq!(call.assert_within(CHECK, CHECK.budget()).unwrap().context, None);
}
