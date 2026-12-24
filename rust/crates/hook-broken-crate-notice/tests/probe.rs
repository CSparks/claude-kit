use std::time::Instant;

use hook_broken_crate_notice::CHECK;
use hook_core::testing::{TempDir, TestCall};
use serde_json::json;

#[test]
fn time_of_the_ordinary_path() {
    let slots = TempDir::new("probe");
    let call = TestCall::new(json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "session_id": "S1" }))
        .cwd("D:/dev/claude-kit")
        .env("CLAUDE_KIT_BUILD_SLOT_DIR", &slots.path(""))
        .build();
    let calls = 1000;
    let started = Instant::now();
    for _ in 0..calls {
        assert!(!CHECK.run(&call).unwrap().is_refusal());
    }
    println!("ordinary path: {} us per call", started.elapsed().as_micros() / calls);
}
