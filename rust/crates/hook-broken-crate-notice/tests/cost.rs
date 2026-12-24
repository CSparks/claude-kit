//! What one call costs, and that unchanged markers are not opened again.

use std::fs::{self, File, FileTimes};
use std::time::SystemTime;

use hook_broken_crate_notice::CHECK;
use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::Check;
use kit_base::iso_time::iso_string;
use serde_json::json;

fn marker(crate_dir: &str, writer: &str) -> String {
    let at = iso_string(TEST_NOW_MS - 60_000);
    json!({ "crate": crate_dir, "writer": writer, "since": at, "checkedAt": at, "told": [] }).to_string()
}

fn call(repo: &TempDir, slots: &TempDir) -> TestCall {
    TestCall::new(json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "session_id": "S1", "agent_id": "agentBreaker" }))
        .cwd(&repo.path(""))
        .env("CLAUDE_KIT_BUILD_SLOT_DIR", &slots.path(""))
}

#[test]
fn a_call_starts_no_program_and_stays_in_its_time() {
    let (repo, slots) = (TempDir::new("cost-repo"), TempDir::new("cost-slots"));
    assert!(!call(&repo, &slots).assert_within(CHECK, CHECK.budget()).expect("no markers").is_refusal());
    slots.write("broken-crates/a.json", &marker(&repo.path(""), "S1|agentAnother"));
    assert!(!call(&repo, &slots).assert_within(CHECK, CHECK.budget()).expect("another's marker").is_refusal());
}

#[test]
fn a_marker_is_opened_again_only_when_its_file_changed() {
    let (repo, slots) = (TempDir::new("cache-repo"), TempDir::new("cache-slots"));
    repo.write(".git/HEAD", "ref: refs/heads/main\n");
    repo.write(".git/objects/info/packs", "");
    repo.write(".git/refs/heads/.keep", "");
    repo.write(".ai/config.yml", "");
    let file = slots.write("broken-crates/a.json", &marker(&repo.path(""), "S1|agentAnother"));
    let stamped = |at: SystemTime| {
        let times = FileTimes::new().set_modified(at);
        File::options().write(true).open(&file).and_then(|open| open.set_times(times)).expect("file time");
    };
    let written = fs::metadata(&file).and_then(|meta| meta.modified()).expect("file time");
    let refused = || call(&repo, &slots).run(CHECK).expect("never a fault").is_refusal();
    assert!(!refused());

    // The same size and time: the call does not look inside.
    fs::write(&file, marker(&repo.path(""), "S1|agentBreaker")).expect("marker");
    stamped(written);
    assert!(!refused());

    stamped(written + std::time::Duration::from_secs(1));
    assert!(refused());
}
