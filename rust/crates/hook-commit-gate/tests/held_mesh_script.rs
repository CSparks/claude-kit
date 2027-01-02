//! A mesh script held unchecked is judged at its commit by the pre-write check, which reads its dial labels. The commit is
//! answered by that judgement, never by a gate that did not finish.

use hook_commit_gate::CHECK;
use hook_core::testing::TestCall;
use hook_core::Call;
use serde_json::{json, Value};
use tree_changes::testing::Repo;

const SCRIPT: &str = "assets/meshes/wheel.rhai";

fn call(repo: &Repo, payload: Value) -> Call {
    let mut call = TestCall::new(payload).cwd(&repo.dir.path("repo")).now_ms(kit_base::Clock::system().now_ms).build();
    call.env = repo.env.for_event();
    call
}

/// A write of `content` that pre-write was ended before it judged, as a run past its limit or a crash leaves it.
fn held_write(repo: &Repo, content: &str) {
    let file = repo.dir.path(&format!("repo/{SCRIPT}"));
    let payload = json!({
        "hook_event_name": "PreToolUse", "session_id": "S1", "tool_name": "Write",
        "tool_input": { "file_path": file, "content": content },
    });
    hook_pre_write::CHECK.at_limit(&call(repo, payload));
    repo.write(SCRIPT, content);
    repo.git(&["add", "--", SCRIPT]);
}

fn commit(repo: &Repo) -> Option<String> {
    let command = format!("git commit -m \"wheel KIT-T1\" -- {SCRIPT}");
    let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "S1", "tool_name": "Bash", "tool_input": { "command": command } });
    CHECK.run(&call(repo, payload)).expect("judged").refusal
}

fn rapid_game() -> Repo {
    let repo = Repo::new();
    repo.write("rust/assets/rg-meshkit-script/LOW_POLY.md", "a RapidGame checkout\n");
    repo
}

const DIAL: &str = "#{ name: \"wood\", label: \"Wood color\" }\n";

#[test]
fn a_held_mesh_script_with_dial_labels_is_judged_and_passes() {
    let repo = rapid_game();
    held_write(&repo, DIAL);
    assert_eq!(commit(&repo), None);
}

#[test]
fn a_held_mesh_script_that_breaks_a_rule_is_still_refused_by_that_rule() {
    let repo = rapid_game();
    held_write(&repo, &format!("{DIAL}fn reach() {{ 6.5 }}\n"));
    let refused = commit(&repo).expect("refused");
    assert!(refused.contains("magic-numbers"), "{refused}");
}
