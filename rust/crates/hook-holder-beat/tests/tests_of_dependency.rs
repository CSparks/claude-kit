//! A build that has a crate as a dependency lets an edit of that crate's own tests in, and nothing of which that is not
//! certain; a build of the crate itself holds both (KIT-T2620).

mod game;

use hook_core::testing::TempDir;
use kit_base::Env;
use kit_broker::slots::build_write_hold::{compiling_holds, hold_beside_tests, HoldContext};
use kit_broker::slots::cargo_scope_dirs::compiled_scope;
use serde_json::{json, Value};

const NOW: i64 = 1_767_323_045_678;

/// A game that has `ui` as a dependency, in one workspace.
fn workspace() -> TempDir {
    let temp = TempDir::new("tests-of-dependency");
    temp.write("Cargo.toml", "[workspace]\nmembers = [\"game\", \"ui\"]\nresolver = \"2\"\n");
    temp.write("game/Cargo.toml", "[package]\nname = \"game\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[dependencies]\nui = { path = \"../ui\" }\n");
    temp.write("game/src/lib.rs", "#[cfg(test)]\nmod game_tests;\n");
    temp.write("game/src/game_tests.rs", "");
    temp.write("ui/Cargo.toml", "[package]\nname = \"ui\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    temp.write("ui/src/lib.rs", "pub mod paint;\n");
    temp.write("ui/src/paint/mod.rs", "mod solid;\n#[cfg(test)]\npub(crate) mod helpers;\n");
    temp.write("ui/src/paint/solid.rs", "fn drawn() {}\n\n#[cfg(test)]\n#[path = \"solid_tests.rs\"]\nmod tests;\n");
    temp.write("ui/src/paint/solid_tests.rs", "mod cases;\n");
    temp.write("ui/src/paint/cases.rs", "");
    temp.write("ui/src/paint/helpers.rs", "");
    temp.write("ui/tests/live.rs", "");
    temp
}

fn hold(temp: &TempDir, command: &[&str]) -> Value {
    let args: Vec<String> = command.iter().map(|word| word.to_string()).collect();
    let root = kit_base::jspath::realpath(&temp.path(".")).unwrap();
    let scope = compiled_scope(&args, &root, "cargo", &Env::from_process());
    assert!(scope.crates > 0, "{}", scope.reason);
    json!({ "scope": scope.scope, "scopeVia": scope.via })
}

fn is_held(temp: &TempDir, hold: &Value, file: &str) -> bool {
    let (cwd, env) = (kit_base::jspath::realpath(&temp.path(".")).unwrap(), Env::from_process());
    let at = HoldContext { cwd: &cwd, env: &env, kit_root: "", now_ms: NOW, unreachable: &|_| false };
    let held = !compiling_holds(file, Some(std::slice::from_ref(hold)), at).unwrap().is_empty();
    assert!(!(held && hold_beside_tests(file, std::slice::from_ref(hold), at).is_some()), "{file}");
    held
}

const TESTS: [&str; 4] = ["ui/src/paint/solid_tests.rs", "ui/src/paint/cases.rs", "ui/src/paint/helpers.rs", "ui/tests/live.rs"];

#[test]
fn a_build_of_the_game_lets_the_tests_of_its_dependency_be_edited() {
    let temp = workspace();
    for command in [["test", "-p", "game", "--no-run"].as_slice(), &["build", "-p", "game"]] {
        let hold = hold(&temp, command);
        for file in TESTS {
            assert!(!is_held(&temp, &hold, file), "{command:?} {file}");
        }
        for file in ["ui/src/lib.rs", "ui/src/paint/mod.rs", "ui/src/paint/solid.rs", "game/src/game_tests.rs"] {
            assert!(is_held(&temp, &hold, file), "{command:?} {file}");
        }
    }
}

#[test]
fn a_build_of_the_crate_itself_holds_its_tests() {
    let temp = workspace();
    let own = hold(&temp, &["test", "-p", "ui"]);
    let all = hold(&temp, &["test", "--workspace"]);
    for hold in [&own, &all] {
        for file in TESTS {
            assert!(is_held(&temp, hold, file), "{file}");
        }
    }
    // A round of a game's build and the crate's own has the paths of both.
    let mut round = hold(&temp, &["test", "-p", "game"]);
    for key in ["scope", "scopeVia"] {
        match (&mut round[key], &own[key]) {
            (Value::Array(paths), Value::Array(more)) => paths.extend(more.iter().cloned()),
            (Value::Object(via), Value::Object(more)) => via.extend(more.clone()),
            _ => unreachable!(),
        }
    }
    assert!(is_held(&temp, &round, TESTS[0]));
}

/// Each change leaves some doubt, or has the library read the file.
#[test]
fn a_file_that_is_not_certain_to_be_of_the_tests_alone_stays_held() {
    let cases = [
        ("ui/src/paint/mod.rs", "mod solid;\npub mod solid_tests;\n", "a second line without the condition"),
        ("ui/src/paint/solid.rs", "// #[cfg(test)]\n#[path = \"solid_tests.rs\"]\nmod tests;\n", "the condition is a comment"),
        ("ui/src/paint/solid.rs", "#[cfg(any(test, feature = \"x\"))]\n#[path = \"solid_tests.rs\"]\nmod tests;\n", "a feature turns it on"),
        ("ui/src/paint/solid.rs", "#[cfg(not(test))]\n#[path = \"solid_tests.rs\"]\nmod tests;\n", "the opposite condition"),
        ("ui/src/paint/solid.rs", "#[cfg(test)]\nuse x::y;\n#[path = \"solid_tests.rs\"]\nmod tests;\n", "the condition is another item's"),
        ("ui/src/lib.rs", "pub mod paint;\nconst S: &str = include_str!(\"paint/solid_tests.rs\");\n", "its text is read"),
        ("ui/src/lib.rs", "pub mod paint;\ninclude!(\"more.rs\");\n", "a file that cannot be followed"),
        ("ui/build.rs", "fn main() {}\n", "a build script reads what it likes"),
        ("ui/Cargo.toml", "[package]\nname = \"ui\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[lib]\npath = \"src/paint/mod.rs\"\n", "a root of its own"),
    ];
    for (file, text, why) in cases {
        let temp = workspace();
        temp.write(file, text);
        assert!(is_held(&temp, &hold(&temp, &["test", "-p", "game"]), TESTS[0]), "{why}");
    }
    let temp = workspace();
    assert!(is_held(&temp, &hold(&temp, &["test", "-p", "game"]), "ui/src/paint/new.rs"), "no line names it");
}

/// The whole check: the edit lands at once, and its log line says beside which build and why.
#[test]
fn the_edit_lands_at_once_and_says_why() {
    let game = game::Crate::new("beside-tests");
    game.temp.write("repo/src/f0.rs", "#[cfg(test)]\nmod checks;\n");
    game.temp.write("repo/src/f0/checks.rs", "x();\n");
    game.build_starts();
    let slot = game.temp.path("slots/slot-000");
    let mut build: Value = serde_json::from_slice(&std::fs::read(&slot).unwrap()).unwrap();
    let source = game.temp.path("repo/src");
    build["scope"] = json!([source]);
    build["scopeVia"] = json!({ source: "other -> game" });
    game.temp.write("slots/slot-000", &build.to_string());
    assert_eq!(game.edit("a", "src/f0/checks.rs", 0).refusal, None);
    let line = game.lines().pop().unwrap();
    assert_eq!(line["outcome"], "landed: the build reads the crate without its tests, and the file is one of them");
    assert!(game.edit("a", "src/f1.rs", 0).refusal.is_some());
}
