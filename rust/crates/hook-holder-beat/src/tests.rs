//! A build that takes its hold between the guard's look at the holds and the edit's mark.

use std::thread;
use std::time::Duration;

use hook_core::testing::{TempDir, TestCall};
use kit_base::Clock;
use kit_broker::lock::hostname;
use kit_broker::slots::build_write_hold::note_edit_landed;
use kit_broker::slots::landed_edits::note_landed;
use kit_broker::slots::write_window::Place;
use serde_json::json;

use super::*;

const WRITER: &str = "s|a";
const SLOT: &str = "slots/slot-000";
const HELD: Duration = Duration::from_millis(600);

fn game(label: &str) -> TempDir {
    let temp = TempDir::new(label);
    temp.write("repo/Cargo.toml", "[package]\nname = \"game\"\n");
    temp.write("repo/src/lib.rs", "x();\n");
    temp.write("repo/README.md", "x\n");
    assert!(std::process::Command::new("git").args(["init", "-q"]).arg(temp.path("repo")).status().unwrap().success());
    temp
}

fn call(temp: &TempDir, file: &str) -> Call {
    let input = json!({ "file_path": temp.path(&format!("repo/{file}")), "old_string": "x", "new_string": "y" });
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_use_id": temp.path(file), "session_id": "s", "agent_id": "a", "tool_input": input });
    let mut call = TestCall::new(payload).cwd(&temp.path("repo")).kit_root(&temp.path("runtime/abc1234"));
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Ok(value) = std::env::var(name) {
            call = call.env(name, &value);
        }
    }
    let folders = [("CLAUDE_KIT_TURN_STATE", "state"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("CLAUDE_KIT_REAP_STAMP_DIR", "kit"), ("USERPROFILE", "home"), ("HOME", "home")];
    for (name, folder) in folders {
        call = call.env(name, &temp.path(folder));
    }
    call.env("CLAUDE_KIT_HOOK_LIMIT_MS", "35000").build()
}

fn marks(temp: &TempDir) -> Vec<Value> {
    let files = std::fs::read_dir(temp.path("slots/admitted")).into_iter().flatten().flatten();
    files.map(|entry| serde_json::from_slice(&std::fs::read(entry.path()).unwrap()).unwrap()).collect()
}

#[test]
fn an_edit_that_meets_the_hold_after_its_mark_waits_and_drops_the_mark() {
    let temp = game("mark-hold");
    std::fs::create_dir_all(temp.path("slots")).unwrap();
    let call = call(&temp, "src/lib.rs");
    let mut edit = Edit::of(&call).unwrap();
    assert!(edit.refusal(WRITER).unwrap().is_none(), "no build holds the file");
    let repo = temp.path("repo");
    let hold = json!({ "host": hostname(), "pid": std::process::id(), "writer": "o|x", "scope": [repo], "ts": "2026-01-02T03:04:00.000Z", "cwd": repo, "label": "cargo test" });
    let slot = temp.write(SLOT, &hold.to_string());
    let met = edit.held_after_mark(WRITER).unwrap().expect("the build that started since");
    assert!(marks(&temp).is_empty(), "the build would wait for an edit that waits for it");
    thread::scope(|scope| {
        let ends = scope.spawn(|| {
            thread::sleep(HELD);
            let marked = marks(&temp).len();
            std::fs::remove_file(&slot).unwrap();
            marked
        });
        assert_eq!(edit.wait_out(WRITER, met).unwrap().refusal, None);
        assert!(!std::path::Path::new(&slot).exists(), "it landed while the build ran");
        assert_eq!(ends.join().unwrap(), 0);
    });
    assert_eq!(marks(&temp).len(), 1, "it is on its way to landing");
}

/// Once an edit of the message has landed, the mark of its crate stays while the next one waits, though the transcript does
/// not hold the landed one's answer yet: a build would compile the half.
#[test]
fn a_half_landed_message_keeps_its_mark_while_an_edit_waits() {
    for landed in [false, true] {
        let temp = game("mark-half");
        let mut call = call(&temp, "src/lib.rs");
        let named = |id: &str, file: &str| {
            let input = json!({ "file_path": temp.path(&format!("repo/{file}")) });
            format!("{}\n", json!({ "type": "assistant", "message": { "id": "m1", "content": [{ "type": "tool_use", "id": id, "name": "Edit", "input": input }] } }))
        };
        let transcript = temp.write("agent-a.jsonl",&format!("{}{}", named("t1", "src/other.rs"), named("t2", "src/lib.rs")));
        let input = json!({ "file_path": temp.path("repo/src/lib.rs"), "old_string": "x", "new_string": "y" });
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_use_id": "t2", "transcript_path": transcript, "session_id": "s", "agent_id": "a", "tool_input": input });
        call.payload = TestCall::new(payload).build().payload;
        let edit = Edit::of(&call).unwrap();
        if landed {
            note_landed("t1", WRITER, edit.now, Place { cwd: &call.cwd, env: &call.env }).unwrap();
        }
        edit.mark_the_message(WRITER).unwrap();
        assert_eq!(marks(&temp).len(), 1);
        edit.unmark_waiting(WRITER);
        assert_eq!(marks(&temp).len(), usize::from(landed));
    }
}

#[test]
fn an_edit_that_another_check_of_its_event_refuses_keeps_no_mark() {
    let temp = game("mark-refused");
    let edited = call(&temp, "src/lib.rs");
    assert_eq!(CHECK.run(&edited).unwrap().refusal, None);
    assert_eq!(marks(&temp).len(), 1);
    CHECK.call_refused(&edited);
    assert!(marks(&temp).is_empty());
}

#[test]
fn an_ordinary_edit_is_marked_until_it_lands_and_a_file_no_build_reads_never() {
    let temp = game("mark-land");
    let edited = call(&temp, "src/lib.rs");
    assert_eq!(CHECK.run(&edited).unwrap().refusal, None);
    let [mark] = marks(&temp).try_into().expect("one mark");
    assert_eq!((&mark["kind"], &mark["writer"]), (&json!("admitted"), &json!(WRITER)));
    let left = mark["until"].as_i64().unwrap() - Clock::system().now_ms;
    assert!((110_000..=120_000).contains(&left), "it counts from when it is written, not from the event's start: {left} ms");
    let edit = Edit::of(&edited).unwrap();
    note_edit_landed(&edit.file, WRITER, edit.at()).unwrap();
    assert!(marks(&temp).is_empty());
    assert_eq!(CHECK.run(&call(&temp, "README.md")).unwrap().refusal, None);
    assert!(marks(&temp).is_empty());
}
