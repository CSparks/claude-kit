//! An edit of a file no module reaches, beside a build of a large crate, costs no read of the whole crate once its files
//! are known, and a declaration written since is seen.

mod game;

use std::fs::File;
use std::time::{Duration, SystemTime};

use game::{Crate, LONG_MS, SESSION};
use hook_core::testing::TestCall;
use hook_holder_beat::CHECK;
use serde_json::json;

const FILES: usize = 3000;

/// A file written this long ago is settled: what is worked out from it may be kept.
fn settle(path: &str) {
    File::options().write(true).open(path).unwrap().set_modified(SystemTime::now() - Duration::from_secs(60)).unwrap();
}

#[test]
fn an_unreached_file_of_a_large_crate_lands_inside_the_budget() {
    let game = Crate::new("unreached-budget");
    let body = "pub fn f() -> u32 { 1 }\n".repeat(40);
    for n in 0..FILES {
        let path = format!("repo/src/filler{n}.rs");
        game.temp.write(&path, &body);
        settle(&game.temp.path(&path));
    }
    game.temp.write("repo/src/orphan.rs", "x();\n");
    game.build_starts();
    let built = game.call(SESSION, "a", "src/orphan.rs", LONG_MS);
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "session_id": SESSION, "agent_id": "a", "tool_input": built.payload.tool_input() });
    let mut call = TestCall::new(payload).cwd(&built.cwd).kit_root(&built.kit_root);
    for name in ["PATH", "PATHEXT", "SystemRoot", "CLAUDE_KIT_TURN_STATE", "CLAUDE_KIT_HOLDERS_DIR", "CLAUDE_KIT_BUILD_SLOT_DIR", "CLAUDE_KIT_REAP_STAMP_DIR", "USERPROFILE", "HOME", "CLAUDE_KIT_HOOK_LIMIT_MS"] {
        call = call.env(name, built.env.get(name).unwrap_or(""));
    }
    let answer = call.assert_within(CHECK, CHECK.budget()).unwrap();
    assert_eq!(answer.refusal, None);

    let declaring = std::fs::read_to_string(game.temp.path("repo/src/lib.rs")).unwrap() + "pub mod orphan;\n";
    game.temp.write("repo/src/lib.rs", &declaring);
    game.waits_for_the_build("a", "src/orphan.rs");
}
