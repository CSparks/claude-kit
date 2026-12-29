//! An edit that takes an item away while the crate still names it is refused with the places (KIT-T2547).

use hook_core::testing::{TempDir, TestCall};
use hook_holder_beat::CHECK;
use serde_json::{json, Value};

struct Crate {
    temp: TempDir,
}

const BALL: &str = "pub const RADIUS: f32 = 1.0;\nconst LIMIT: u32 = 3;\npub fn roll() -> u32 {\n    LIMIT\n}\n";

impl Crate {
    fn new() -> Self {
        let temp = TempDir::new("holder-beat-removal");
        temp.write("repo/Cargo.toml", "[package]\nname = \"game\"\n");
        temp.write("repo/src/lib.rs", "pub mod ball;\npub mod door;\n");
        temp.write("repo/src/ball.rs", BALL);
        temp.write("repo/src/door.rs", "use crate::ball::{roll, RADIUS};\n// roll on\npub fn open() -> f32 {\n    roll();\n    RADIUS\n}\n");
        assert!(std::process::Command::new("git").args(["init", "-q"]).arg(temp.path("repo")).status().unwrap().success());
        Self { temp }
    }

    /// The refusal's text, or None when the call passes.
    fn run(&self, tool: &str, input: Value) -> Option<String> {
        let temp = &self.temp;
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "session_id": "s", "tool_input": input });
        let mut call = TestCall::new(payload).cwd(&temp.path("repo"));
        for name in ["PATH", "PATHEXT", "SystemRoot"] {
            if let Ok(value) = std::env::var(name) {
                call = call.env(name, &value);
            }
        }
        for (name, folder) in [("CLAUDE_KIT_TURN_STATE", "state"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("USERPROFILE", "home"), ("HOME", "home")] {
            call = call.env(name, &temp.path(folder));
        }
        call.run(CHECK).unwrap().refusal
    }

    fn edit(&self, old: &str, new: &str) -> Option<String> {
        self.run("Edit", json!({ "file_path": self.temp.path("repo/src/ball.rs"), "old_string": old, "new_string": new }))
    }
}

#[test]
fn a_private_item_taken_away_before_its_last_use_is_refused_with_the_line() {
    let game = Crate::new();
    let refusal = game.edit("const LIMIT: u32 = 3;\n", "").expect("the file still names it");
    assert!(refusal.contains("LIMIT") && refusal.contains("src/ball.rs:3"), "{refusal}");
    assert_eq!(game.edit("    LIMIT\n", "    3\n"), None, "the user moves first");
    assert_eq!(game.edit("const LIMIT: u32 = 3;\npub fn roll() -> u32 {\n    LIMIT\n}", "pub fn roll() -> u32 {\n    3\n}"), None, "both at once");
}

#[test]
fn a_public_item_used_in_another_file_is_refused_with_every_place() {
    let game = Crate::new();
    let refusal = game.edit("pub const RADIUS: f32 = 1.0;\n", "").expect("door.rs reads it");
    assert!(refusal.contains("src/door.rs:1") && refusal.contains("src/door.rs:5"), "{refusal}");
    let renamed = game.edit("pub fn roll()", "pub fn spin()").expect("door.rs calls the old name");
    assert!(renamed.contains("src/door.rs:4") && !renamed.contains("src/door.rs:2"), "a comment is no use: {renamed}");
    let written = game.run("Write", json!({ "file_path": game.temp.path("repo/src/ball.rs"), "content": "pub fn roll() {}\n" })).expect("RADIUS goes");
    assert!(written.contains("RADIUS"), "{written}");
}

/// The same spelling is not the same item.
#[test]
fn an_enum_variant_or_another_crates_item_of_the_same_name_is_no_use() {
    let game = Crate::new();
    game.temp.write("repo/src/door.rs", "use other_crate::RADIUS;\npub fn open() -> f32 {\n    RADIUS\n}\n");
    game.temp.write("repo/src/kind.rs", "pub enum Size {\n    RADIUS,\n    LIMIT,\n}\npub fn size() -> Size {\n    Size::RADIUS\n}\n");
    assert_eq!(game.edit("pub const RADIUS: f32 = 1.0;\n", ""), None);
    let with_variant = format!("{BALL}enum Cap {{\n    LIMIT,\n}}\n");
    game.temp.write("repo/src/ball.rs", &with_variant);
    assert_eq!(game.edit("const LIMIT: u32 = 3;\npub fn roll() -> u32 {\n    LIMIT\n}", "pub fn roll() -> u32 {\n    Cap::LIMIT as u32\n}"), None);
}

/// The order that passes is in the refusal, and it does pass (KIT-T2563).
#[test]
fn a_refusal_shows_the_order_that_passes() {
    let game = Crate::new();
    let refusal = game.edit("pub fn roll()", "pub fn spin()").expect("door.rs calls the old name");
    for part in ["judged one at a time, in the order sent", "In one file: one Edit that covers the definition and every use", "1. add the new item and keep the old, 2. move the uses, 3. take the old away last"] {
        assert!(refusal.contains(part), "{part}: {refusal}");
    }
    assert_eq!(game.edit("pub fn roll()", "pub fn spin() -> u32 {\n    LIMIT\n}\npub fn roll()"), None, "1. the new one beside the old");
}

#[test]
fn a_refusal_names_its_own_check_and_can_be_excluded_on_its_own() {
    let game = Crate::new();
    let refusal = game.edit("const LIMIT: u32 = 3;\n", "").expect("still named");
    assert!(refusal.contains("check-id removed-in-use") && refusal.contains("exclude"), "{refusal}");
    game.temp.write("repo/.claude-kit-ignore.yaml", "removed-in-use:\n  - \"**/ball.rs\"\n");
    assert_eq!(game.edit("const LIMIT: u32 = 3;\n", ""), None);
}

/// `ball.rs` with a private function `spot` and its one call, and the same file with `spot` as a method of `Gate`.
const FREE: &str = "pub struct Gate;\nfn spot() -> u32 {\n    1\n}\npub fn use_it(_g: &Gate) -> u32 {\n    spot()\n}\n";
const METHOD: &str = "pub struct Gate;\nimpl Gate {\n    fn spot(&self) -> u32 {\n        1\n    }\n}\npub fn use_it(g: &Gate) -> u32 {\n    g.spot() + Gate::spot(g) + Self::spot(g)\n}\n";

fn rewritten(game: &Crate, content: &str) -> Option<String> {
    game.run("Write", json!({ "file_path": game.temp.path("repo/src/ball.rs"), "content": content }))
}

/// KIT-T2570.
#[test]
fn a_function_that_becomes_a_method_passes_once_its_users_moved() {
    let game = Crate::new();
    game.temp.write("repo/src/door.rs", "pub fn open() {}\n");
    game.temp.write("repo/src/ball.rs", FREE);
    assert_eq!(rewritten(&game, METHOD), None);
}

#[test]
fn a_function_that_becomes_a_method_is_refused_while_an_old_use_is_left() {
    let game = Crate::new();
    game.temp.write("repo/src/door.rs", "pub fn open() {}\n");
    game.temp.write("repo/src/ball.rs", FREE);
    for old in ["spot()", "Some(1).map(spot)", "let f: fn() -> u32 = spot;"] {
        let refusal = rewritten(&game, &format!("{METHOD}fn late() {{\n    {old}\n}}\n")).unwrap_or_else(|| panic!("{old} is left"));
        assert!(refusal.contains("spot: src/ball.rs:11"), "{old}: {refusal}");
    }
}

#[test]
fn a_method_of_another_type_with_the_same_name_hides_no_use() {
    let game = Crate::new();
    game.temp.write("repo/src/other.rs", "pub struct Die;\nimpl Die {\n    pub fn roll(&self) -> u32 {\n        6\n    }\n}\n");
    let refusal = game.edit("pub fn roll() -> u32", "pub fn spin() -> u32").expect("door.rs calls the free function");
    assert!(refusal.contains("src/door.rs:4") && !refusal.contains("other.rs"), "{refusal}");
    game.temp.write("repo/src/door.rs", "pub fn open() {}\n");
    assert_eq!(game.edit("pub fn roll() -> u32", "pub fn spin() -> u32"), None, "the other type's method is no use");
}

#[test]
fn an_item_that_is_still_declared_or_has_moved_passes() {
    let game = Crate::new();
    assert_eq!(game.edit("pub const RADIUS: f32 = 1.0;", "pub const RADIUS: f32 = 2.0;"), None);
    assert_eq!(game.edit("pub const RADIUS: f32 = 1.0;", "pub use crate::sizes::RADIUS;"), None);
    game.temp.write("repo/src/sizes.rs", "pub const RADIUS: f32 = 1.0;\n");
    assert_eq!(game.edit("pub const RADIUS: f32 = 1.0;\n", ""), None, "it is declared elsewhere now");
    assert_eq!(game.edit("    LIMIT\n", "    4\n"), None, "nothing is taken away");
}
