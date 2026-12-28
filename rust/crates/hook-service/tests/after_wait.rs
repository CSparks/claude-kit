//! A shell command that waited for a build is judged by the tree as it is after the wait (KIT-T2506).

use std::thread;
use std::time::Duration;

use hook_core::run::Runner;
use hook_core::testing::TestCall;
use hook_parity::{kit_root, Side};
use hook_service::hooks::ported;
use kit_base::Clock;
use serde_json::json;

const HELD: Duration = Duration::from_millis(1500);

#[test]
fn an_edit_that_lands_during_the_wait_is_not_discarded_by_the_checkout_that_waited() {
    let mut side = Side::new("after-wait");
    let slots = format!("{}/slots", side.dir);
    side.env.set("CLAUDE_KIT_BUILD_SLOT_DIR", &slots);
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("repo/src/a.rs", "one\n");
    side.git(&["config", "core.autocrlf", "false"]);
    side.git(&["add", "-A"]);
    side.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "init"]);
    let hold = json!({ "host": kit_broker::lock::hostname(), "pid": std::process::id(), "writer": "o|x", "scope": [side.repo], "ts": "2026-01-02T03:04:00.000Z", "cwd": side.repo, "label": "cargo test -p game" });
    side.write("slots/slot-000", &hold.to_string());

    let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "cwd": side.repo, "tool_name": "Bash", "tool_use_id": "w1", "tool_input": { "command": "git checkout -- src/a.rs" } });
    let call = side.env.iter().fold(TestCall::new(payload).cwd(&side.repo).kit_root(&kit_root()), |call, (name, value)| call.env(name, value)).build();
    let mut call = call;
    call.clock = Clock::system();
    let runner = Runner::new(ported());
    let answered = thread::scope(|scope| {
        let waiting = scope.spawn(|| runner.answer(&call).expect("answered"));
        thread::sleep(HELD);
        assert!(!waiting.is_finished(), "the checkout waits for the build");
        side.write("repo/src/a.rs", "another agent's edit\n");
        std::fs::remove_file(format!("{slots}/slot-000")).unwrap();
        waiting.join().unwrap()
    });
    let said = &answered.outcome.stderr;
    assert!(said.contains("git checkout over uncommitted files would lose"), "the tree was judged before the edit: {said}");
    assert!(said.contains("the build has ended; run it again"), "{said}");
}
