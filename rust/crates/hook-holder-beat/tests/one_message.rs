//! The edits of one message stand together: after a refused one the later ones are refused (KIT-T2564).

use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_holder_beat::CHECK;
use kit_broker::lock::hostname;
use serde_json::{json, Value};

const SLOT: &str = "slots/slot-000";
const BALL: &str = "pub const RADIUS: f32 = 1.0;\npub fn roll() {}\n";
const DOOR: &str = "use crate::ball::RADIUS;\npub fn open() -> f32 {\n    RADIUS\n}\n";

struct Crate {
    temp: TempDir,
}

impl Crate {
    fn new(label: &str) -> Self {
        let temp = TempDir::new(label);
        temp.write("repo/Cargo.toml", "[package]\nname = \"game\"\n");
        temp.write("repo/src/lib.rs", "pub mod ball;\npub mod door;\n");
        temp.write("repo/src/ball.rs", BALL);
        temp.write("repo/src/door.rs", DOOR);
        assert!(Command::new("git").args(["init", "-q"]).arg(temp.path("repo")).status().unwrap().success());
        Self { temp }
    }

    /// Another writer's build holds the crate.
    fn build_starts(&self) {
        let repo = self.temp.path("repo");
        let hold = json!({ "host": hostname(), "pid": std::process::id(), "writer": "o|x", "scope": [repo], "ts": "2026-01-02T03:04:00.000Z", "cwd": repo, "label": "cargo test" });
        self.temp.write(SLOT, &hold.to_string());
    }

    fn build_ends(&self) {
        std::fs::remove_file(self.temp.path(SLOT)).unwrap();
    }

    /// The refusal of an edit of `file` that is call `call` of the message `message`, or None when it passes.
    fn edit(&self, message: &str, call: &str, file: &str, old: &str, new: &str) -> Option<String> {
        self.edit_later(0, message, call, file, (old, new))
    }

    /// `edit`, sent `later_ms` after the other calls.
    fn edit_later(&self, later_ms: i64, message: &str, call: &str, file: &str, change: (&str, &str)) -> Option<String> {
        self.send("", later_ms, message, call, file, change)
    }

    /// The edit of the subagent `agent` ("" for the main thread).
    fn send(&self, agent: &str, later_ms: i64, message: &str, call: &str, file: &str, (old, new): (&str, &str)) -> Option<String> {
        let temp = &self.temp;
        let id = format!("toolu_{agent}{message}_{call}");
        let line = json!({ "type": "assistant", "message": { "id": message, "content": [{ "type": "tool_use", "id": id, "name": "Edit" }] } });
        // A transcript of this name is read as it is, for a subagent too.
        let path = temp.path("agent-all.jsonl");
        let before = std::fs::read_to_string(&path).unwrap_or_default();
        temp.write("agent-all.jsonl", &format!("{before}{line}\n"));
        let mut payload = json!({
            "hook_event_name": "PreToolUse", "tool_name": "Edit", "session_id": "s", "tool_use_id": id, "transcript_path": path,
            "tool_input": { "file_path": temp.path(&format!("repo/{file}")), "old_string": old, "new_string": new },
        });
        if !agent.is_empty() {
            payload["agent_id"] = Value::from(agent);
        }
        let mut hook = TestCall::new(payload).cwd(&temp.path("repo"));
        for name in ["PATH", "PATHEXT", "SystemRoot"] {
            if let Ok(value) = std::env::var(name) {
                hook = hook.env(name, &value);
            }
        }
        for (name, folder) in [("CLAUDE_KIT_TURN_STATE", "state"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("USERPROFILE", "home"), ("HOME", "home")] {
            hook = hook.env(name, &temp.path(folder));
        }
        // A limit this short leaves no time to wait: a held edit is refused as at the end of a wait.
        if std::path::Path::new(&temp.path(SLOT)).exists() {
            hook = hook.env("CLAUDE_KIT_HOOK_LIMIT_MS", "1");
        }
        let mut hook = hook.build();
        hook.clock.now_ms += later_ms;
        CHECK.run(&hook).unwrap().refusal
    }
}

const TAKE_AWAY: (&str, &str) = ("pub const RADIUS: f32 = 1.0;\n", "");
const MOVE_USE: (&str, &str) = ("use crate::ball::RADIUS;\npub fn open() -> f32 {\n    RADIUS\n}\n", "pub fn open() -> f32 {\n    1.0\n}\n");

#[test]
fn the_definition_first_refuses_the_users_behind_it_and_the_next_message_is_free() {
    let game = Crate::new("message-definition-first");
    let first = game.edit("m1", "1", "src/ball.rs", TAKE_AWAY.0, TAKE_AWAY.1).expect("door.rs reads it");
    assert!(first.contains("removed-in-use"), "{first}");
    let second = game.edit("m1", "2", "src/door.rs", MOVE_USE.0, MOVE_USE.1).expect("same message");
    assert!(second.contains("earlier edit of this message") && second.contains("ball.rs"), "{second}");
    assert!(game.edit("m1", "3", "src/ball.rs", "pub fn roll() {}", "pub fn roll() {\n}").is_some(), "every later one");
    assert_eq!(game.edit("m2", "1", "src/door.rs", MOVE_USE.0, MOVE_USE.1), None, "the users first, in the next message");
}

/// The rest of a message is held back however long it takes to send, past the 30 s a build's refusal lasts.
#[test]
fn a_late_edit_of_the_same_message_is_refused_too() {
    let game = Crate::new("message-late");
    game.edit("m1", "1", "src/ball.rs", TAKE_AWAY.0, TAKE_AWAY.1).expect("door.rs reads it");
    assert!(game.edit_later(120_000, "m1", "2", "src/door.rs", MOVE_USE).is_some());
}

#[test]
fn the_users_first_and_the_definition_last_both_pass() {
    let game = Crate::new("message-users-first");
    assert_eq!(game.edit("m1", "1", "src/door.rs", MOVE_USE.0, MOVE_USE.1), None);
    std::fs::write(game.temp.path("repo/src/door.rs"), MOVE_USE.1).unwrap();
    assert_eq!(game.edit("m1", "2", "src/ball.rs", TAKE_AWAY.0, TAKE_AWAY.1), None);
}

/// KIT-T2562: the edit that removes a function and those that move its callers, sent in one message, removal first.
#[test]
fn a_function_removed_ahead_of_its_callers_takes_the_whole_message_with_it() {
    let game = Crate::new("message-function");
    let caller = "pub fn open() {\n    crate::ball::roll();\n}\n";
    game.temp.write("repo/src/door.rs", caller);
    let removal = game.edit("m1", "1", "src/ball.rs", "pub fn roll() {}\n", "").expect("door.rs calls it");
    assert!(removal.contains("removed-in-use") && removal.contains("src/door.rs:2"), "{removal}");
    let next = game.edit("m1", "2", "src/door.rs", "    crate::ball::roll();\n", "").expect("the caller waits with the removal");
    assert!(next.contains("earlier edit of this message"), "{next}");
}

/// KIT-T2565: another writer added a line to a file just before a message that changes it and its neighbours. The first
/// edit of that file is refused and so is every edit of the crate behind it, so nothing is left for the writer to undo.
#[test]
fn a_file_another_writer_holds_is_refused_from_the_first_edit_and_the_rest_waits() {
    let game = Crate::new("message-claimed");
    assert_eq!(game.send("other", 0, "o1", "1", "src/ball.rs", ("pub fn roll() {}\n", "pub fn roll() {}\n// one more\n")), None);
    let first = game.send("mine", 0, "m1", "1", "src/ball.rs", ("pub fn roll() {}\n", "pub fn spin() {}\n")).expect("held by the other");
    assert!(first.contains("agent other") && first.contains("claims --done \"") && first.contains("/src/ball.rs\""), "{first}");
    let next = game.send("mine", 0, "m1", "2", "src/door.rs", MOVE_USE).expect("written around the refused file");
    assert!(next.contains("earlier edit of this message"), "{next}");
    assert_eq!(game.send("other", 0, "o2", "1", "src/door.rs", MOVE_USE), None, "the other writer is not held back");
}

/// KIT-T2571: a build refuses a message's edit; the next message starts while that refusal still stands and goes on past
/// its 30 s. Its first edit is refused by it, so the later ones are refused too: a lapse is decided once per message.
#[test]
fn a_refusal_left_from_an_earlier_message_holds_the_whole_of_the_next_one() {
    let game = Crate::new("message-lapse");
    game.build_starts();
    game.edit("m1", "1", "src/ball.rs", "pub fn roll() {}", "pub fn roll() {\n}").expect("the build holds it");
    game.build_ends();
    let first = game.edit_later(20_000, "m2", "1", "src/door.rs", MOVE_USE).expect("the refusal still stands");
    assert!(first.contains("earlier edit of this batch"), "{first}");
    let late = game.edit_later(45_000, "m2", "2", "src/ball.rs", ("pub fn roll() {}", "pub fn spin() {}\npub fn roll() {}"));
    let late = late.expect("the same message, past the lapse");
    assert!(late.contains("earlier edit of this message"), "{late}");
    assert_eq!(game.edit_later(45_000, "m3", "1", "src/door.rs", MOVE_USE), None, "the next message is judged afresh");
}

/// The check itself is as before: a message of its own that takes a used item away is refused each time.
#[test]
fn a_used_item_stays_refused_in_a_later_message() {
    let game = Crate::new("message-again");
    for message in ["m1", "m2"] {
        let text = game.edit(message, "1", "src/ball.rs", TAKE_AWAY.0, TAKE_AWAY.1).expect("still used");
        assert!(text.contains("removed-in-use"), "{text}");
    }
}
