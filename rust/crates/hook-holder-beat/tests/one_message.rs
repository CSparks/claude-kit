//! The edits of one message stand together: after a refused one the later ones are refused (KIT-T2564).

use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_holder_beat::CHECK;
use kit_broker::lock::hostname;
use kit_broker::slots::landed_edits::note_landed;
use kit_broker::slots::write_window::Place;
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

    /// Adds a line to the transcript the hook reads; a file of this name is read as it is, for a subagent too.
    fn record(&self, line: Value) {
        let before = std::fs::read_to_string(self.temp.path("agent-all.jsonl")).unwrap_or_default();
        self.temp.write("agent-all.jsonl", &format!("{before}{line}\n"));
    }

    /// The harness notes a request to the model, which answers with a new message.
    fn request(&self, at: &str) {
        self.record(json!({ "type": "api-request", "timestamp": format!("2026-01-02T{at}Z") }));
    }

    /// The edit of the subagent `agent` ("" for the main thread).
    fn send(&self, agent: &str, later_ms: i64, message: &str, call: &str, file: &str, change: (&str, &str)) -> Option<String> {
        let id = format!("toolu_{agent}{message}_{call}");
        self.record(json!({ "type": "assistant", "message": { "id": message, "content": [{ "type": "tool_use", "id": id, "name": "Edit" }] } }));
        self.judge(agent, later_ms, &id, file, change)
    }

    /// The hook's answer on the call `id`, whatever the transcript holds of it.
    fn judge(&self, agent: &str, later_ms: i64, id: &str, file: &str, (old, new): (&str, &str)) -> Option<String> {
        let temp = &self.temp;
        let path = temp.path("agent-all.jsonl");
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

/// KIT-T2572: the harness writes a call to the transcript after the hook has judged it, so a message is told apart by
/// the request that began it, which is on disk long before.
#[test]
fn a_message_the_transcript_does_not_hold_yet_is_held_until_the_next_request() {
    let game = Crate::new("message-unwritten");
    game.request("03:04:00.000");
    game.judge("", 0, "toolu_1", "src/ball.rs", TAKE_AWAY).expect("door.rs reads it");
    let next = game.judge("", 1_000, "toolu_2", "src/door.rs", MOVE_USE).expect("the same message");
    assert!(next.contains("earlier edit of this message"), "{next}");
    game.request("03:05:00.000");
    assert_eq!(game.judge("", 60_000, "toolu_3", "src/door.rs", MOVE_USE), None, "the next message is judged afresh");
    let left = std::fs::read_dir(game.temp.path("slots/message-refusals")).unwrap().count();
    assert_eq!(left, 0, "a mark whose message is over is not kept, or every later edit would read it");
}

impl Crate {
    /// The transcript line of the call `id` of the message `message`, an edit of `file`.
    fn names(&self, message: &str, id: &str, file: &str) {
        let input = json!({ "file_path": self.temp.path(&format!("repo/{file}")) });
        self.record(json!({ "type": "assistant", "message": { "id": message, "content": [{ "type": "tool_use", "id": id, "name": "Edit", "input": input }] } }));
    }

    fn answered(&self, id: &str, failed: bool) {
        self.record(json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": id, "is_error": failed }] } }));
    }

    /// Another writer changes `ball.rs` and holds it.
    fn ball_is_taken() -> Self {
        let game = Crate::new("message-ahead");
        assert_eq!(game.send("other", 0, "o1", "1", "src/ball.rs", ("pub fn roll() {}\n", "pub fn roll() {}\n// one more\n")), None);
        game
    }

    fn door(&self, id: &str) -> Option<String> {
        self.judge("mine", 0, id, "src/door.rs", MOVE_USE)
    }
}

/// KIT-T2581: a later edit of the message is of another writer's file, and the transcript holds it when the first is
/// judged: no edit of the message is taken.
#[test]
fn a_file_another_writer_holds_later_in_the_message_refuses_its_first_edit() {
    let game = Crate::ball_is_taken();
    game.names("m1", "a", "src/door.rs");
    game.names("m1", "b", "src/ball.rs");
    let first = game.door("a").expect("the message also edits the held file");
    assert!(first.contains("src/ball.rs") && first.contains("agent other") && first.contains("KIT-T2581"), "{first}");
    game.answered("a", true);
    let second = game.judge("mine", 0, "b", "src/ball.rs", ("pub fn roll() {}\n", "pub fn spin() {}\n"));
    assert!(second.is_some(), "the held file stays refused");
    game.names("m2", "c", "src/door.rs");
    assert_eq!(game.door("c"), None, "a message without the held file is free");
}

/// An edit that already landed leaves nothing to refuse as a whole: the rest is judged file by file.
#[test]
fn a_message_that_already_landed_an_edit_is_judged_file_by_file() {
    let game = Crate::ball_is_taken();
    game.names("m1", "a", "src/lib.rs");
    game.names("m1", "b", "src/door.rs");
    game.names("m1", "c", "src/ball.rs");
    game.answered("a", false);
    assert_eq!(game.door("b"), None);
}

/// KIT-T2718: the harness writes an answer about a tenth of a second late, when the next edit is judged already.
#[test]
fn an_edit_that_landed_counts_before_the_transcript_holds_its_answer() {
    let game = Crate::ball_is_taken();
    for (id, file) in [("a", "src/lib.rs"), ("b", "src/door.rs"), ("c", "src/ball.rs")] {
        game.names("m1", id, file);
    }
    let note = |call: &str| {
        let env = kit_base::Env::from_pairs([("CLAUDE_KIT_BUILD_SLOT_DIR", game.temp.path("slots").as_str())]);
        note_landed(call, "s|mine", kit_base::Clock::system().now_ms, Place { cwd: "", env: &env }).unwrap();
    };
    note("z");
    assert!(game.door("b").is_some(), "only another message's edit has landed");
    note("a");
    std::fs::remove_dir_all(game.temp.path("slots/message-refusals")).unwrap();
    assert_eq!(game.door("b"), None);
}

/// A transcript that does not hold the call shows nothing of its message.
#[test]
fn a_message_the_transcript_does_not_hold_is_judged_file_by_file() {
    let game = Crate::ball_is_taken();
    game.names("m1", "b", "src/ball.rs");
    assert_eq!(game.door("a"), None);
}

impl Crate {
    /// The files marked as on their way.
    fn marked(&self) -> Vec<String> {
        let folder = std::fs::read_dir(self.temp.path("slots/admitted")).into_iter().flatten().flatten();
        let mut files: Vec<String> = folder
            .filter_map(|entry| serde_json::from_slice::<Value>(&std::fs::read(entry.path()).ok()?).ok())
            .filter_map(|mark| Some(mark["file"].as_str()?.rsplit('/').next()?.to_string()))
            .collect();
        files.sort();
        files
    }
}

/// KIT-T2592: a build that asks once the first edit is in waits for every file of the message.
#[test]
fn the_first_edit_of_a_message_marks_all_its_files() {
    let game = Crate::new("message-marks");
    game.names("m1", "a", "src/door.rs");
    game.names("m1", "b", "src/ball.rs");
    assert_eq!(game.door("a"), None);
    assert_eq!(game.marked(), ["door.rs", "repo"]);
}

/// KIT-T2716: no build reads a draft under `target/`, so edits of it mark no crate.
#[test]
fn drafts_under_target_mark_no_crate() {
    let game = Crate::new("message-drafts");
    let drafts = ["target/draft/a.rs", "target/draft/b.rs"];
    for file in drafts {
        game.temp.write(&format!("repo/{file}"), "// a\n");
        game.names("m1", file, file);
    }
    assert_eq!(game.judge("mine", 0, drafts[0], drafts[0], ("// a", "// b")), None);
    assert!(!game.marked().contains(&"repo".to_string()), "{:?}", game.marked());
}

/// KIT-T2592: a build that compiles only a later file of the message keeps the first edit out too, and nothing stays marked.
#[test]
fn a_build_of_a_later_file_of_the_message_holds_its_first_edit() {
    let game = Crate::new("message-build-ahead");
    game.temp.write("repo/other/Cargo.toml", "[package]\nname = \"other\"\n");
    game.temp.write("repo/other/src/lib.rs", "pub fn there() {}\n");
    let other = game.temp.path("repo/other");
    let hold = json!({ "host": hostname(), "pid": std::process::id(), "writer": "o|x", "scope": [other], "ts": "2026-01-02T03:04:00.000Z", "cwd": other, "label": "cargo test" });
    game.temp.write(SLOT, &hold.to_string());
    game.names("m1", "a", "src/door.rs");
    game.names("m1", "b", "other/src/lib.rs");
    assert!(game.door("a").is_some(), "the message's other file is compiling");
    assert_eq!(game.marked(), Vec::<String>::new());
    game.build_ends();
    assert_eq!(game.door("a"), None);
}

impl Crate {
    /// Sends a message of edits, all of them in the transcript before the first is judged, and saves those that pass.
    /// Answers with each edit's refusal.
    fn message(&self, message: &str, edits: &[(&str, &str, &str)]) -> Vec<Option<String>> {
        let id = |at: usize| format!("toolu_{message}_{at}");
        for (at, (file, old, new)) in edits.iter().enumerate() {
            let input = json!({ "file_path": self.temp.path(&format!("repo/{file}")), "old_string": old, "new_string": new });
            let call = json!({ "type": "tool_use", "id": id(at), "name": "Edit", "input": input });
            self.record(json!({ "type": "assistant", "message": { "id": message, "content": [call] } }));
        }
        let judged = edits.iter().enumerate().map(|(at, (file, old, new))| {
            let refusal = self.judge("", 0, &id(at), file, (old, new));
            if refusal.is_none() {
                let path = self.temp.path(&format!("repo/{file}"));
                let text = std::fs::read_to_string(&path).unwrap();
                std::fs::write(&path, text.replacen(old, new, 1)).unwrap();
            }
            self.answered(&id(at), refusal.is_some());
            refusal
        });
        judged.collect()
    }
}

const RENAME: (&str, &str, &str) = ("src/ball.rs", "pub const RADIUS", "pub const REACH");

/// A rename sent in one message, the definition first, is judged by what the message leaves (KIT-T2564).
#[test]
fn a_rename_whose_uses_follow_in_the_same_message_passes() {
    let game = Crate::new("message-rename");
    let judged = game.message("m1", &[RENAME, ("src/door.rs", "ball::RADIUS", "ball::REACH"), ("src/door.rs", "    RADIUS\n", "    REACH\n")]);
    assert_eq!(judged, [None, None, None]);
}

#[test]
fn a_rename_that_leaves_a_use_is_refused_with_the_place_and_takes_the_message_with_it() {
    let game = Crate::new("message-rename-left");
    let judged = game.message("m1", &[RENAME, ("src/door.rs", "ball::RADIUS", "ball::REACH")]);
    let first = judged[0].as_deref().expect("door.rs still reads it");
    assert!(first.contains("removed-in-use") && first.contains("src/door.rs:3") && !first.contains("src/door.rs:1"), "{first}");
    assert!(first.contains("1 later edit(s) seen"), "{first}");
    assert!(judged[1].is_some(), "nothing of the message lands");
}

/// Only an edit that would land counts: one whose old text is not there, or is there twice, leaves the use.
#[test]
fn a_later_edit_that_would_fail_moves_no_use() {
    for old in ["    RADIUS;\n", "RADIUS"] {
        let game = Crate::new("message-rename-fails");
        let judged = game.message("m1", &[RENAME, ("src/door.rs", old, "REACH")]);
        assert!(judged[0].as_deref().is_some_and(|text| text.contains("src/door.rs:3")), "{judged:?}");
    }
}

/// A later edit of a file on another machine is neither opened nor counted, however its path is spelled.
#[test]
fn a_later_edit_on_another_machine_is_never_opened() {
    for path in [r"\\kit-no-such-host.invalid\share\src\door.rs", "//kit-no-such-host.invalid/share/src/door.rs", r"\\.\pipe\door.rs"] {
        let game = Crate::new("message-remote");
        let calls = [("toolu_m1_0", game.temp.path("repo/src/ball.rs")), ("toolu_m1_1", path.to_string())];
        for (id, file) in calls {
            let input = json!({ "file_path": file, "old_string": "ball::RADIUS", "new_string": "ball::REACH" });
            game.record(json!({ "type": "assistant", "message": { "id": "m1", "content": [{ "type": "tool_use", "id": id, "name": "Edit", "input": input }] } }));
        }
        let refusal = game.judge("", 0, "toolu_m1_0", RENAME.0, (RENAME.1, RENAME.2)).expect("door.rs still reads it");
        assert!(refusal.contains("No later edit of this message was seen"), "{path}: {refusal}");
    }
}

/// The edits of an earlier message, and those sent before this one, are not later ones.
#[test]
fn an_edit_of_another_message_moves_no_use() {
    let game = Crate::new("message-rename-other");
    let refused = game.message("m1", &[RENAME]);
    assert!(refused[0].is_some());
    let input = json!({ "file_path": game.temp.path("repo/src/door.rs"), "old_string": MOVE_USE.0, "new_string": MOVE_USE.1 });
    game.record(json!({ "type": "assistant", "message": { "id": "m0", "content": [{ "type": "tool_use", "id": "toolu_m0", "name": "Edit", "input": input }] } }));
    assert!(game.message("m2", &[RENAME])[0].is_some());
}

const HARMLESS: (&str, &str) = ("pub fn roll() {}\n", "pub fn roll() {\n}\n");

/// KIT-T2685: the harness, or another check, turns down an edit without this one hearing of it. The transcript shows it.
#[test]
fn an_edit_refused_elsewhere_holds_back_the_later_ones_of_its_crate_and_names_them_together() {
    let game = Crate::new("message-refused-elsewhere");
    game.temp.write("repo/other/Cargo.toml", "[package]\nname = \"other\"\n");
    for file in ["other/src/lib.rs", "target/probe.rs", "notes.md"] {
        game.temp.write(&format!("repo/{file}"), HARMLESS.0);
    }
    let sent = [("a", "src/door.rs"), ("b", "src/ball.rs"), ("c", "other/src/lib.rs"), ("d", "target/probe.rs"), ("e", "notes.md"), ("f", "src/lib.rs")];
    for (id, file) in sent {
        game.names("m1", id, file);
    }
    game.answered("a", true);
    let ball = game.judge("", 0, "b", "src/ball.rs", HARMLESS).expect("written around the refused door.rs");
    assert!(ball.contains("earlier edit of this message to this crate (src/door.rs)"), "{ball}");
    assert!(ball.contains("in one new message: src/door.rs, src/ball.rs, src/lib.rs"), "{ball}");
    game.answered("b", true);
    for (id, file) in [("c", "other/src/lib.rs"), ("d", "target/probe.rs"), ("e", "notes.md")] {
        assert_eq!(game.judge("", 0, id, file, HARMLESS), None, "{file} is no part of the crate's change");
        game.answered(id, false);
    }
    let last = game.judge("", 0, "f", "src/lib.rs", ("pub mod door;\n", "pub mod door;\n\n")).expect("the same crate");
    assert!(last.contains("in one new message: src/door.rs, src/ball.rs, src/lib.rs"), "{last}");
    game.answered("f", true);
    game.names("m2", "g", "src/ball.rs");
    assert_eq!(game.judge("", 0, "g", "src/ball.rs", HARMLESS), None, "the next message is judged afresh");
}

/// An edit sent behind this one, or one that landed, holds nothing back.
#[test]
fn only_a_refused_edit_ahead_of_it_holds_an_edit_back() {
    let game = Crate::new("message-refused-behind");
    for (id, file) in [("a", "src/door.rs"), ("b", "src/ball.rs"), ("c", "src/lib.rs")] {
        game.names("m1", id, file);
    }
    game.answered("a", false);
    game.answered("c", true);
    assert_eq!(game.judge("", 0, "b", "src/ball.rs", HARMLESS), None);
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
