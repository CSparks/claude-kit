//! The refusal of an edit that another writer's build holds, in a submodule, with crates the writer left unchecked.

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_file_rules::crate_checks::{record_check, CheckRecord};
use hook_holder_beat::CHECK;
use kit_base::paths::git_root_of_file;
use kit_base::Env;
use kit_broker::lock::hostname;
use kit_store::tool_writes::writer_id;
use kit_store::turn_state::TurnStore;
use serde_json::json;

const SESSION: &str = "s";
const AGENT: &str = "me";

fn git(dir: &str, args: &[&str]) -> String {
    let identity = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"];
    let done = std::process::Command::new("git").args(identity).args(args).current_dir(dir).output().expect("git");
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8_lossy(&done.stdout).trim().to_string()
}

#[test]
fn a_build_refusal_names_the_unchecked_crates_and_starts_nothing() {
    let temp = TempDir::new("holder-beat-refusal");
    for name in ["edited", "landed"] {
        temp.write(&format!("outer/sub/{name}/Cargo.toml"), &format!("[package]\nname = \"{name}\"\n"));
        temp.write(&format!("outer/sub/{name}/src/lib.rs"), "x();\n");
    }
    let (outer, sub) = (temp.path("outer"), temp.path("outer/sub"));
    for repo in [&outer, &sub] {
        git(repo, &["init", "-q"]);
    }
    git(&sub, &["add", "-A"]);
    git(&sub, &["commit", "-qm", "one"]);
    let pin = format!("160000,{},sub", git(&sub, &["rev-parse", "HEAD"]));
    git(&outer, &["update-index", "--add", "--cacheinfo", &pin]);
    git(&outer, &["commit", "-qm", "one"]);
    let file = temp.write("outer/sub/edited/src/lib.rs", "y();\n");

    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_TURN_STATE", &temp.path("state"));
    let tree = git_root_of_file(&file, &env);
    let turns = TurnStore { dir: temp.path("state"), uid: None, dry_run: false };
    let writer = writer_id(SESSION, AGENT);
    for path in ["edited/src/lib.rs", "landed/src/lib.rs"] {
        turns.append_record(&tree, "toolwrites", &json!({ "w": writer, "p": path, "ts": TEST_NOW_MS - 2000 }));
    }
    let other = CheckRecord { writer: "o|x".into(), ts: TEST_NOW_MS - 10, ok: true, scope: Vec::new(), failed: None, unfinished: false };
    record_check(&turns, &tree, &other, &env);
    let pid = std::process::id();
    let hold = json!({ "host": hostname(), "pid": pid, "writer": "o|x", "scope": [temp.path("outer/sub/edited")], "ts": "2026-01-02T03:04:00.000Z", "cwd": sub, "label": "cargo check" });
    temp.write(&format!("slots/slot-000-{pid}-a"), &hold.to_string());

    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "session_id": SESSION, "agent_id": AGENT, "tool_input": { "file_path": file } });
    let mut call = TestCall::new(payload).cwd(&sub);
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Ok(value) = std::env::var(name) {
            call = call.env(name, &value);
        }
    }
    let call = call
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
        .env("CLAUDE_KIT_HOLDERS_DIR", &temp.path("holders"))
        .env("CLAUDE_KIT_BUILD_SLOT_DIR", &temp.path("slots"))
        // No time to wait: the refusal itself is measured.
        .env("CLAUDE_KIT_HOOK_LIMIT_MS", "1")
        .env("USERPROFILE", &temp.path("home"))
        .env("HOME", &temp.path("home"));
    let answer = call.assert_within(CHECK, CHECK.budget()).unwrap();
    let stderr = answer.refusal.expect("the build holds the file");
    assert!(stderr.contains("YOUR CRATE IS LEFT HALF EDITED") && stderr.contains("/outer/sub/edited"), "{stderr}");
    assert!(!stderr.contains("/landed "), "a crate with no uncommitted edit is not named: {stderr}");
}
