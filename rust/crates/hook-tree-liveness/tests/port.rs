#[path = "../../hook-edit-rules/tests/compare/mod.rs"]
mod compare;

use compare::both;
use hook_core::testing::{TempDir, TestCall};
use hook_core::Check;
use hook_parity::Side;
use hook_tree_liveness::CHECK;
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("other/.ai/config.yml", "");
    side.write("other/changed.js", "x();\n");
    let done = std::process::Command::new("git").args(["init", "-q"]).arg(format!("{}/other", side.dir)).status().unwrap();
    assert!(done.success());
}

#[test]
fn a_live_foreign_repo_is_warned_of_as_the_hook_does() {
    let foreign = |side: &Side| json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_input": { "file_path": format!("{}/other/a.js", side.dir) } });
    let own = |side: &Side| json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_input": { "file_path": format!("{}/a.js", side.repo) } });
    let once = both(CHECK, seed, &[&foreign]);
    assert_eq!(once.differs, None);
    assert!(once.javascript.stderr.contains("looks LIVE"), "{}", once.javascript.stderr);
    // The second edit of the turn says nothing.
    let twice: [&dyn Fn(&Side) -> Value; 2] = [&foreign, &foreign];
    assert_eq!(both(CHECK, seed, &twice).differs, None);
    assert_eq!(both(CHECK, seed, &[&own]).differs, None);
}

#[test]
fn an_edit_in_the_sessions_own_repo_starts_nothing() {
    let temp = TempDir::new("tree-liveness");
    temp.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    temp.write("repo/.git/config", "[core]\n\trepositoryformatversion = 0\n");
    std::fs::create_dir_all(temp.path("repo/.git/objects")).unwrap();
    std::fs::create_dir_all(temp.path("repo/.git/refs")).unwrap();
    let file = temp.write("repo/a.js", "x();\n");
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_input": { "file_path": file } });
    let answer = TestCall::new(payload).cwd(&temp.path("repo")).assert_within(&hook_tree_liveness::TreeLiveness, CHECK.budget()).unwrap();
    assert_eq!(answer.notes, "");
}
