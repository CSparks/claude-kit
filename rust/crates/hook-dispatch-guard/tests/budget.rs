//! An ordinary launch is answered inside 50 ms and starts no program.

#[allow(dead_code)]
mod world;

use std::time::Instant;

use hook_core::testing::TestCall;
use hook_core::{Budget, Check};
use hook_dispatch_guard::CHECK;
use hook_parity::kit_root;
use serde_json::json;

const TAGS: &str = "[difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m] [prior-work-checked: none]";

/// A checkout with a broker section and no daemon: the broker's reader asks git which files are tracked.
#[test]
fn a_brokered_checkout_is_counted() {
    let sides = world::pair(&|side| side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\nbroker:\n  repos:\n    - name: root\n      path: .\n"));
    let side = &sides[1];
    let prompt = format!("[job: build] {TAGS} [paths: src/laps.rs] fix KIT-T9002. Leave it compiling.");
    let input = json!({ "subagent_type": "claude-kit:implementer", "description": "[Sonnet 5.6] laps", "model": "sonnet", "prompt": prompt });
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent", "session_id": "budget", "cwd": side.repo, "tool_input": input });
    let call = || side.env.iter().fold(TestCall::new(payload.clone()).cwd(&side.repo).kit_root(&kit_root()).now_ms(world::now_ms()), |call, (name, value)| call.env(name, value));
    for turn in ["first", "second"] {
        let asked = call().build();
        let _ = Check::run(CHECK, &asked);
        println!("brokered, {turn} launch: {} programs", asked.env.starts() + asked.env.shared_starts());
    }
}

/// Every check builds its refusal's footer, which asks what the transcript showed: a long session must not pay per check.
#[test]
fn a_launch_in_a_long_session_does_not_read_the_transcript_again() {
    const TRANSCRIPT_BYTES: usize = 50_000_000;
    let sides = world::pair(&|_| {});
    let side = &sides[1];
    let row = format!("{}\n", json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": "word ".repeat(2_000) }] } }));
    side.write("t.jsonl", &row.repeat(TRANSCRIPT_BYTES / row.len()));
    let prompt = format!("[job: build] {TAGS} [paths: src/laps.rs] fix KIT-T9002, the lap counter. Leave it compiling.");
    let input = json!({ "subagent_type": "claude-kit:implementer", "description": "[Sonnet 5.6] laps", "model": "sonnet", "prompt": prompt });
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent", "session_id": "budget", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir), "tool_input": input });
    let call = || side.env.iter().fold(TestCall::new(payload.clone()).cwd(&side.repo).kit_root(&kit_root()).now_ms(world::now_ms()), |call, (name, value)| call.env(name, value));
    // The first ask in the life of the service parses the file.
    let _ = Check::run(CHECK, &call().build());
    let started = Instant::now();
    let _ = Check::run(CHECK, &call().build());
    println!("a launch beside {TRANSCRIPT_BYTES} bytes: {:.1} ms", started.elapsed().as_secs_f64() * 1e3);
    call().assert_within(CHECK, Budget::ORDINARY).expect("no fault");
}

/// A plan brief is matched against every recorded decision. The first one of a process reads and weighs them; the next
/// must not pay for that again.
#[test]
fn a_plan_brief_in_a_store_of_many_decisions_holds_its_time() {
    const DECISIONS: usize = 2400;
    let sides = world::pair(&|side| {
        let body = "1. Every lantern keeps its own wick, oil and shutter, and is trimmed before the watch changes.\n".repeat(20);
        for n in 100..100 + DECISIONS {
            side.write(&format!("repo/.ai/decisions/KIT-D{n}-lanterns.md"), &format!("---\nid: KIT-D{n}\ntitle: Lantern {n} is trimmed at watch {n}\n---\n{body}"));
        }
    });
    let side = &sides[1];
    let prompt = "[job: plan] [difficulty: very-hard; systems=4 root=system proof=numeric ref=no coupling=shared context=l] [read-only: a plan] [rulings-checked: none apply: a fixture] plan the harbour ferry timetable";
    let input = json!({ "subagent_type": "claude-kit:analyst-max", "description": "[Opus 5.6] ferries", "model": "opus", "prompt": prompt });
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent", "session_id": "budget", "cwd": side.repo, "tool_input": input });
    let call = || side.env.iter().fold(TestCall::new(payload.clone()).cwd(&side.repo).kit_root(&kit_root()).now_ms(world::now_ms()), |call, (name, value)| call.env(name, value));
    let _ = Check::run(CHECK, &call().build());
    let warm = call().build();
    let started = Instant::now();
    let _ = Check::run(CHECK, &warm);
    println!("a plan brief beside {DECISIONS} decisions: {:.1} ms warm, {:?}", started.elapsed().as_secs_f64() * 1e3, warm.env.parts());
    call().assert_within(CHECK, Budget::ORDINARY).expect("no fault");
}

#[test]
fn an_ordinary_launch_starts_no_program() {
    let sides = world::pair(&|_| {});
    let side = &sides[1];
    let writer = format!("[job: build] {TAGS} [paths: src/laps.rs] fix KIT-T9002, the lap counter. Leave it compiling.");
    let reader = format!("[job: research] {TAGS} read why KIT-T9002 skips a lap.");
    for (kind, prompt) in [("claude-kit:implementer", writer), ("claude-kit:researcher", reader)] {
        let input = json!({ "subagent_type": kind, "description": "[Sonnet 5.6] laps", "model": "sonnet", "prompt": prompt });
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent", "session_id": "budget", "cwd": side.repo, "tool_input": input });
        let call = || side.env.iter().fold(TestCall::new(payload.clone()).cwd(&side.repo).kit_root(&kit_root()).now_ms(world::now_ms()), |call, (name, value)| call.env(name, value));
        let first = call().build();
        let started = Instant::now();
        let _ = Check::run(CHECK, &first);
        println!("{kind}: {:.1} ms, {} programs", started.elapsed().as_secs_f64() * 1e3, first.env.starts() + first.env.shared_starts());
        assert_eq!(first.env.starts() + first.env.shared_starts(), 0, "{kind}: the first launch starts a program");
        let warm = call().build();
        let started = Instant::now();
        let _ = Check::run(CHECK, &warm);
        println!("{kind}: {:.1} ms warm", started.elapsed().as_secs_f64() * 1e3);
        let answer = call().assert_within(CHECK, Budget::ORDINARY).expect("no fault");
        assert!(answer.refusal.is_none(), "{kind}: {:?}", answer.refusal);
    }
}
