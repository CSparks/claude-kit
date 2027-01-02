//! The stop of an agent whose transcript is 300 MB still records what the run cost. It reads the whole file, so it does
//! that after its answer and after the agent's row says it ended, and no call waits for it.

use std::fs;
use std::io::{BufWriter, Write};

use hook_agent_roster::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_core::Event;
use hook_parity::kit_root;
use serde_json::json;

#[test]
fn the_cost_of_a_300_mb_run_is_recorded_after_the_answer() {
    let dir = TempDir::new("roster-large");
    dir.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let made = kit_base::exec::git_try(&["init", "-q"], &dir.path("repo"), &kit_base::Env::from_process());
    assert!(made.ok, "{}", made.out);
    let path = dir.write("home/projects/p/s1/subagents/agent-a1.jsonl", "");
    let mut file = BufWriter::new(fs::File::create(&path).unwrap());
    let result = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t", "content": "a line of output\n".repeat(6_000) }] } }).to_string();
    for n in 0..3_000 {
        let step = json!({ "type": "assistant", "message": { "id": format!("m{n}"), "usage": { "cache_read_input_tokens": 250_000 }, "content": [] } });
        writeln!(file, "{step}\n{result}").unwrap();
    }
    drop(file);
    assert!(fs::metadata(&path).unwrap().len() > 300 * 1024 * 1024);

    assert!(CHECK.after_answer(Event::SubagentStop));
    let event = json!({ "hook_event_name": "SubagentStop", "session_id": "s1", "agent_id": "a1", "agent_transcript_path": path });
    let call = [("CLAUDE_HOME", "home"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_TURN_STATE", "state")]
        .iter()
        .fold(TestCall::new(event).cwd(&dir.path("repo")).kit_root(&kit_root()), |call, (name, folder)| call.env(name, &dir.path(folder)));
    call.run(CHECK).expect("the check runs");
    let ledger = fs::read_to_string(dir.path("repo/.ai/dispatch-outcomes.jsonl")).unwrap();
    assert!(ledger.contains("\"steps\":3000,\"average_context\":250000"), "{ledger}");
}
