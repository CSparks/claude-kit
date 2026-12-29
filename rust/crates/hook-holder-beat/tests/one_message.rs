//! The edits of one message stand together: after a refused one the later ones are refused (KIT-T2564).

use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_holder_beat::CHECK;
use serde_json::{json, Value};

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

    /// The refusal of an edit of `file` that is call `call` of the message `message`, or None when it passes.
    fn edit(&self, message: &str, call: &str, file: &str, old: &str, new: &str) -> Option<String> {
        self.edit_later(0, message, call, file, (old, new))
    }

    /// `edit`, sent `later_ms` after the other calls.
    fn edit_later(&self, later_ms: i64, message: &str, call: &str, file: &str, (old, new): (&str, &str)) -> Option<String> {
        let temp = &self.temp;
        let id = format!("toolu_{message}_{call}");
        let line = json!({ "type": "assistant", "message": { "id": message, "content": [{ "type": "tool_use", "id": id, "name": "Edit" }] } });
        let path = temp.path("s.jsonl");
        let before = std::fs::read_to_string(&path).unwrap_or_default();
        temp.write("s.jsonl", &format!("{before}{line}\n"));
        let payload = json!({
            "hook_event_name": "PreToolUse", "tool_name": "Edit", "session_id": "s", "tool_use_id": id, "transcript_path": path,
            "tool_input": { "file_path": temp.path(&format!("repo/{file}")), "old_string": old, "new_string": new },
        });
        let mut hook = TestCall::new(payload).cwd(&temp.path("repo"));
        for name in ["PATH", "PATHEXT", "SystemRoot"] {
            if let Ok(value) = std::env::var(name) {
                hook = hook.env(name, &value);
            }
        }
        for (name, folder) in [("CLAUDE_KIT_TURN_STATE", "state"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("USERPROFILE", "home"), ("HOME", "home")] {
            hook = hook.env(name, &temp.path(folder));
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

/// The check itself is as before: a message of its own that takes a used item away is refused each time.
#[test]
fn a_used_item_stays_refused_in_a_later_message() {
    let game = Crate::new("message-again");
    for message in ["m1", "m2"] {
        let text = game.edit(message, "1", "src/ball.rs", TAKE_AWAY.0, TAKE_AWAY.1).expect("still used");
        assert!(text.contains("removed-in-use"), "{text}");
    }
}
