//! A plain read of a named file beside commands the gate does not judge runs with the one line, as a read on its own
//! does (KIT-D239, KIT-T2736). A read whose pipeline does more, or whose file the same call writes, stays refused.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Check;
use hook_query_gate::{CHECK, JUDGE};
use serde_json::json;

fn refused(check: &dyn Check, name: &str, command: &str) -> bool {
    let temp = TempDir::new(name);
    let repo = env!("CARGO_MANIFEST_DIR");
    let call = TestCall::new(json!({
        "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "S1", "agent_id": "a", "cwd": repo,
        "tool_input": { "command": command },
    }))
    .cwd(repo)
    .env("CLAUDE_KIT_SEARCH_LOG_DIR", &temp.path("log"))
    .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
    .kit_root("/k");
    call.run(check).expect("never a fault").is_refusal()
}

#[test]
fn a_plain_read_runs_beside_the_rest_of_its_call() {
    let mixed = [
        "date; tail -3 src/gate.rs",
        "touch target/mark; cat src/gate.rs | head -5",
        "tasklist && tail -n 3 src/gate.rs 2>/dev/null",
        "cargo test -p x > target/t.txt 2>&1; tail -n 3 src/gate.rs",
    ];
    for command in mixed {
        assert!(!refused(CHECK, "mixed-read-runs", command), "{command}");
        assert!(refused(JUDGE, "mixed-read-judged", command), "the judgement alone: {command}");
    }
}

#[test]
fn a_read_that_does_more_than_read_stays_refused() {
    let kept = [
        "cargo test -p x > target/t.txt 2>&1; tail -5 target/t.txt",
        "cargo test -p x 2>&1 | tee target/t.txt; tail -5 target/t.txt",
        "builds --run 'cargo test' --out target/t.txt; tail -5 target/t.txt",
        "date; tail -n 3 src/gate.rs > src/judge.rs",
        "date; tail -n 3 src/gate.rs; cat src/judge.rs > src/gate.rs",
        "date; for f in 1 2; do tail -n 1 src/gate.rs; done",
        "sed -i s/a/b/ src/gate.rs; tail -n 3 src/gate.rs",
        "date; grep -rn fn src; tail -n 3 src/gate.rs",
    ];
    for command in kept {
        assert!(refused(CHECK, "mixed-read-kept", command), "{command}");
    }
}
