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

/// `const _` has no name, so no lifetime `'_` is a use of it (KIT-T2657).
#[test]
fn an_unnamed_constant_is_taken_away_without_a_use() {
    let game = Crate::new();
    let checked = "const _: () = assert!(LIMIT > 2);\n";
    game.temp.write("repo/src/ball.rs", &format!("{BALL}{checked}struct Draft<'a>(&'a u32);\nimpl Draft<'_> {{\n    fn of(_: u32) {{}}\n}}\n"));
    assert_eq!(game.edit(checked, ""), None);
    assert!(game.edit("const LIMIT: u32 = 3;\n", "").is_some(), "a named one is still held");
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
    game.temp.write("repo/Cargo.toml", "[package]\nname = \"game\"\n[dependencies]\nother-crate = \"1\"\n");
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
    for part in ["No later edit of this message was seen","In one file: one Edit that covers the definition and every use", "1. add the new item and keep the old, 2. move the uses, 3. take the old away last"] {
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

/// `ball.rs` with a private function `sign` and its uses, and what each edit of it leaves (KIT-T2621).
const SIGN: &str = "fn sign(bit: u32) -> f32 {\n    1.0\n}\npub fn force() -> f32 {\n    sign(1)\n}\n";

#[test]
fn a_name_that_is_bound_where_it_is_used_is_no_use() {
    let game = Crate::new();
    game.temp.write("repo/src/door.rs", "pub fn open() {}\n");
    let local = [
        "pub fn force() -> f32 {\n    let sign = |bit: u32| if bit == 0 { -1.0 } else { 1.0 };\n    let all = [1, 2].map(|bit| sign(bit) * 2.0);\n    all[0] + sign(1) + Some(1).map(sign).unwrap()\n}\n",
        "pub fn force() -> f32 {\n    let (low, mut sign): (f32, fn(u32) -> f32) = pair(\"}\", '{');\n    if low > 0.0 {\n        return sign(1);\n    }\n    sign(2)\n}\n",
        "pub fn force<F: Fn(u32) -> f32>(sign: F) -> f32 {\n    sign(1)\n}\n",
        "pub fn force(all: &[fn(u32) -> f32]) -> f32 {\n    for sign in all {\n        sign(1);\n    }\n    all.iter().map(|sign| sign(1)).sum()\n}\n",
        "pub fn force(one: Option<fn(u32) -> f32>) -> f32 {\n    if let Some(sign) = one {\n        return sign(1);\n    }\n    0.0\n}\n",
        "pub fn force() -> f32 {\n    fn sign(bit: u32) -> f32 {\n        1.0\n    }\n    sign(1)\n}\n",
        "pub fn force(one: Way) -> f32 {\n    match one {\n        Way::Up(low, sign) if sign(low) > 0.0 => sign(1),\n        Way::Down { sign, .. } | Way::Side { by: ref sign } => {\n            sign(1)\n        }\n        #[cfg(test)]\n        sign => sign.pair::<u8, u8>(1),\n    }\n}\n",
        "pub fn force(all: &[Way], Way { sign, .. }: Way) -> f32 {\n    for Way { sign } in all {\n        sign(1);\n    }\n    all.iter().map(|Way { by: sign }| sign(1));\n    sign(1)\n}\n",
        "pub fn force(one: Way) -> f32 {\n    let Way { by: Some(sign), .. } = one else { return 0.0 };\n    if let Way { sign } = one {\n        return sign(1);\n    }\n    sign(1)\n}\n",
        "pub fn force(one: Way) -> f32 {\n    let all = match one { Way::Up(sign) => match sign(1) { 1.0 => sign(2), other => { sign(3) } }, _ => 0.0 };\n    all\n}\n",
    ];
    for content in local {
        game.temp.write("repo/src/ball.rs", SIGN);
        assert_eq!(rewritten(&game, content), None, "{content}");
    }
    game.temp.write("repo/src/ball.rs", BALL);
    let inner = "pub const RADIUS: f32 = 1.0;\npub fn roll() -> u32 {\n    const LIMIT: u32 = 3;\n    LIMIT\n}\n";
    assert_eq!(rewritten(&game, inner), None, "a constant of the function's own");
}

/// The line of each case that still means the removed function, though the same spelling is bound somewhere near.
#[test]
fn a_use_the_local_name_does_not_reach_is_refused() {
    let game = Crate::new();
    game.temp.write("repo/src/door.rs", "pub fn open() {}\n");
    let left = [
        (3, "pub fn force() -> f32 {\n    let one = 1;\n    let sign = sign(one);\n    sign\n}\n", "the value of the binding"),
        (2, "pub fn force() -> f32 {\n    let before = sign(1);\n    let sign = |bit: u32| 1.0;\n    before + sign(1)\n}\n", "before the binding"),
        (6, "pub fn force() -> f32 {\n    {\n        let sign = |bit: u32| 1.0;\n        sign(1);\n    }\n    sign(1)\n}\n", "after its block"),
        (6, "pub fn force(sign: fn(u32) -> f32) -> f32 {\n    sign(1)\n}\n\npub fn other() -> f32 {\n    sign(1)\n}\n", "another function"),
        (4, "pub fn force() -> f32 {\n    let sign = |bit: u32| 1.0;\n    fn inner() -> f32 {\n        sign(1)\n    }\n    sign(1) + inner()\n}\n", "a function inside does not see it"),
        (3, "pub fn force() -> f32 {\n    let sign = |bit: u32| 1.0;\n    self::sign(1) + sign(1)\n}\n", "a path"),
        (2, "pub fn force(all: &[fn(u32) -> f32]) -> f32 {\n    all.iter().map(|sign| sign(1)).sum::<f32>() + sign(2)\n}\n", "after the closure"),
        (5, "pub fn force(one: Option<fn(u32) -> f32>) -> f32 {\n    if let Some(sign) = one {\n        return sign(1);\n    }\n    sign(1)\n}\n", "after the condition's block"),
        (2, "pub fn force() -> f32 {\n    let sign = |bit: u32| 1.0; let twice = crate::ball::sign(1); twice\n}}\n", "brackets that do not pair"),
        (4, "pub fn force(one: Way) -> f32 {\n    match one {\n        Way::Up(sign) => sign(1),\n        Way::Down => sign(2),\n    }\n}\n", "the arm after"),
        (4, "pub fn force(one: Way) -> f32 {\n    match one {\n        Way::Up(sign) => { sign(1) }\n        Way::Down => sign(2),\n    }\n}\n", "the arm after one with a block"),
        (3, "pub fn force(one: Way) -> f32 {\n    match one {\n        Way::Up { sign: by } => sign(1) + by,\n        _ => 0.0,\n    }\n}\n", "a field of that name in an arm"),
        (3, "pub fn force(one: Way) -> f32 {\n    let Way { sign: by } = one;\n    sign(1) + by\n}\n", "a field of that name in a let"),
        (3, "pub fn force(one: Way) -> f32 {\n    let by = 1.0;\n    let made = Way { sign: sign(1) };\n    by\n}\n", "a value that is made of it"),
        (3, "pub fn force(one: Way) -> f32 {\n    match one {\n        Way::Up => sign(2).pair::<u8, u8>(1), Way::Down(sign) => 0.0,\n    }\n}\n", "a comma between the types of a call"),
        (4, "pub fn force(one: Way) -> f32 {\n    match one {\n        Way::Up => by.pair::<u8, u8>(1),\n        Way::Down => pair::<u8, u8>(sign(2), sign),\n        Way::Side => 0.0,\n    }\n}\n", "a value that reads like a pattern"),
        (3, "pub fn force(one: Way) -> f32 {\n    match one {\n        Way::Up => match sign(1) { by => by },\n        Way::Side(sign) => 0.0,\n    }\n}\n", "the value of a match inside"),
    ];
    for (line, content, why) in left {
        game.temp.write("repo/src/ball.rs", SIGN);
        let refusal = rewritten(&game, content).unwrap_or_else(|| panic!("{why}"));
        assert!(refusal.contains(&format!("sign: src/ball.rs:{line} (")), "{why}: {refusal}");
        assert_eq!(refusal.matches("sign: src/ball.rs:").count(), 1, "{why}: {refusal}");
    }
}

#[test]
fn a_local_name_in_another_file_is_no_use_and_a_call_beside_it_is() {
    let game = Crate::new();
    game.temp.write("repo/src/door.rs", "pub fn open(roll: fn() -> u32) -> u32 {\n    roll()\n}\n");
    assert_eq!(game.edit("pub fn roll()", "pub fn spin()"), None);
    game.temp.write("repo/src/door.rs", "use crate::ball::*;\npub fn open(roll: fn() -> u32) -> u32 {\n    roll()\n}\npub fn shut() -> u32 {\n    roll()\n}\n");
    let refusal = game.edit("pub fn roll()", "pub fn spin()").expect("shut calls the function");
    assert!(refusal.contains("src/door.rs:6") && !refusal.contains("src/door.rs:3"), "{refusal}");
}

/// The path of a module that is spelled like the function is not the function's.
#[test]
fn a_module_of_the_same_name_is_no_use_of_the_function() {
    let game = Crate::new();
    game.temp.write("repo/src/door.rs", "use crate::roll::{Gate, Lock};\npub fn open() -> u32 {\n    crate::roll::spin()\n}\n");
    game.temp.write("repo/src/roll.rs", "pub struct Gate;\npub struct Lock;\npub fn spin() -> u32 {\n    1\n}\n");
    assert_eq!(game.edit("pub fn roll()", "pub fn turn()"), None);
    game.temp.write("repo/src/door.rs", "pub fn open() -> u32 {\n    crate::ball::roll()\n}\n");
    assert!(game.edit("pub fn roll()", "pub fn turn()").is_some());
}

/// KIT-T2706.
#[test]
fn a_module_of_the_same_name_that_is_imported_is_no_use_of_the_function() {
    let game = Crate::new();
    game.temp.write("repo/src/door.rs", "pub fn open() {}\n");
    game.temp.write("repo/src/lords.rs","pub mod drive;\npub mod roll;\npub mod lean;\n");
    game.temp.write("repo/src/lords/roll.rs", "pub fn faces() {}\n");
    let drive = |text: &str| game.temp.write("repo/src/lords/drive.rs", text);
    for text in [
        "use std::fmt::*;\n\nuse super::{roll, lean};\n\npub fn open() {\n    roll::faces();\n    lean::to(roll::BACK);\n}\n",
        "use super::{\n    lean,\n    roll,\n};\npub fn open() {\n    roll::faces()\n}\n",
        "use crate::lords::roll;\npub fn open() {\n    roll::faces()\n}\n",
    ] {
        drive(text);
        assert_eq!(game.edit("pub fn roll()", "pub fn spin()"), None, "{text}");
    }
    for (text, why) in [
        ("use crate::ball::roll;\n", "nothing shows it is a module"),
        ("use crate::ball::roll;\npub fn open() {\n    roll::faces();\n    roll()\n}\n", "it is called too"),
        ("use crate::ball::roll;\npub fn open() {\n    roll::<u8>()\n}\n", "a call with a type"),
        ("mod roll;\nuse crate::ball::roll;\npub fn open() {\n    roll::faces()\n}\n", "the module is the file's own"),
        ("use super::*;\nuse crate::ball::roll;\npub fn open() {\n    roll::faces()\n}\n", "the module may come with the rest"),
        ("use super::roll;\nuse crate::ball::{RADIUS, roll};\npub fn open() {\n    roll::faces()\n}\n", "one of two imports"),
        ("pub use crate::ball::roll;\npub fn open() {\n    roll::faces()\n}\n", "others take it from here"),
        ("use crate::ball::roll as way;\npub fn open() {\n    super::roll::faces()\n}\n", "under another name"),
    ] {
        drive(text);
        assert!(game.edit("pub fn roll()", "pub fn spin()").is_some_and(|said| said.contains("lords/drive.rs")), "{why}");
    }
}

/// KIT-T2625.
#[test]
fn a_path_into_another_crate_is_no_use_and_one_into_this_crate_is() {
    let game = Crate::new();
    game.temp.write("repo/Cargo.toml", "[package]\nname = \"game\"\n[dependencies]\nkit-base.workspace = true\n");
    game.temp.write("repo/src/ball.rs", "fn decoded(text: &str) -> u32 {\n    1\n}\npub fn open() -> u32 {\n    decoded(\"\")\n}\n");
    let away = "pub fn open() -> u32 {\n    kit_base::percent::decoded(\"\").map(::kit_base::percent::decoded)\n}\n";
    assert_eq!(rewritten(&game, away), None);

    game.temp.write("repo/src/ball.rs", BALL);
    let door = |text: &str| game.temp.write("repo/src/door.rs", text);
    for other in ["use kit_base::ball;\npub fn open() -> u32 {\n    ball::roll()\n}\n", "use kit_base::{ball as dice, x};\npub fn open() -> u32 {\n    dice::roll() + kit_base::roll()\n}\n", "pub fn open() {\n    std::ball::roll()\n}\n", "use kit_base::ball::{self, Gate};\npub fn open() {\n    ball::roll()\n}\n", "use kit_base::ball::{Gate, roll};\npub fn open() {\n    roll()\n}\n", "use kit_base::ball;\nuse ball::roll;\npub fn open() {\n    roll()\n}\n"] {
        door(other);
        assert_eq!(game.edit("pub fn roll()", "pub fn spin()"), None, "{other}");
    }
    let own = [
        "use crate::ball;\npub fn open() {\n    ball::roll()\n}\n",
        "pub fn open() {\n    super::ball::roll()\n}\n",
        "pub fn open() {\n    game::ball::roll()\n}\n",
        "use kit_base::x;\nmod kit_base;\npub fn open() { kit_base::roll() }\n",
        // A module of this crate that is named like one it depends on.
        "use crate::kit_base::{self, Gate};\npub fn open() { kit_base::roll() }\n",
        "use crate::{door, kit_base::{Gate, self}};\npub fn open() { kit_base::roll() }\n",
        // By this crate's own name, as its tests and its program take it.
        "use game::ball::roll;\n#[test]\nfn rolls() {\n    roll();\n}\n",
        "mod ball;\nuse ball::roll;\nfn main() {\n    roll()\n}\n",
        "mod std;\nuse std::roll;\nfn main() {\n    roll()\n}\n",
    ];
    for text in own {
        door(text);
        assert!(game.edit("pub fn roll()", "pub fn spin()").is_some(), "{text}");
    }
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
