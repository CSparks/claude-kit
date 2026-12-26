//! An agent dispatched hours ago and still writing its transcript is live work.

use std::time::{SystemTime, UNIX_EPOCH};

use hook_core::testing::{TempDir, TestCall};
use hook_open_fault_dispatch::has_live_work;
use serde_json::json;

#[test]
fn an_agent_past_the_dispatch_window_counts_while_it_writes() {
    let temp = TempDir::new("long-runner");
    let row = json!({ "ts": "2020-01-01T00:00:00.000Z", "id": "a1b2c3d4e5f6", "status": "in-flight", "source": "posttooluse" });
    for entry in ["HEAD", "objects/keep", "refs/keep"] {
        temp.write(&format!("repo/.git/{entry}"), "ref: refs/heads/main\n");
    }
    temp.write("repo/.ai/config.yml", "key: TS\n");
    // The check reconciles the roster it reads, so each question starts from the dispatch row.
    let dispatched = || temp.write("repo/.ai/agents.jsonl", &format!("{row}\n"));
    dispatched();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("after 1970").as_millis() as i64;
    let call = || {
        TestCall::new(json!({ "hook_event_name": "Stop", "session_id": "s1", "cwd": temp.path("repo") }))
            .cwd(&temp.path("repo"))
            .now_ms(now)
            .env("CLAUDE_HOME", &temp.path("claude"))
            .env("CLAUDE_KIT_HOLDERS_DIR", &temp.path("holders"))
            .env("CLAUDE_KIT_BUILD_SLOT_DIR", &temp.path("slots"))
            .env("HOME", &temp.path("home"))
            .env("USERPROFILE", &temp.path("home"))
            .build()
    };
    assert!(!has_live_work(&call()), "a row with no transcript is abandoned");
    temp.write("claude/projects/p/s1/subagents/agent-a1b2c3d4e5f6.jsonl", "{\"type\":\"assistant\"}\n");
    dispatched();
    assert!(has_live_work(&call()));
}
