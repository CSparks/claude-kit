//! A library's failed compile marks its crate as the build ends, and a later build of the same sources ends without cargo.
#![cfg(windows)]

mod support;

use std::process::{Command, Stdio};
use std::time::{Duration, UNIX_EPOCH};

use hook_file_rules::broken_crates::Markers;
use hook_file_rules::crate_checks::{last_compiled, read_checks};
use kit_build::machine::now_ms;
use kit_store::turn_state::{state_dir, TurnStore};
use serde_json::Value;
use support::{Fixture, GAME_LIB, PATIENCE};

/// The path as git names it, not in the temporary folder's short form.
fn long(path: &str) -> String {
    kit_base::jspath::realpath(path).expect("a real path")
}

/// The crate `game` in a repository, with a check record of its own; its folder.
fn tracked(name: &str) -> (Fixture, String) {
    let mut at = Fixture::new(name, 4);
    let checks = at.path("checks");
    at.env.set("CLAUDE_KIT_TURN_STATE", &checks);
    let game = at.game();
    assert!(Command::new("git").args(["init", "-q"]).current_dir(&game).status().unwrap().success());
    (at, game)
}

/// The exit code, what was said and the end line of one build.
fn build(at: &Fixture, args: &[&str]) -> (i32, String, Value) {
    let out = at.rust(&long(&at.path("game")), args).env("CLAUDE_KIT_BUILD_WRITER", "s|a").output().unwrap();
    let line = at.log().into_iter().filter(|line| line["event"] == "end").last().expect("an end line");
    (out.status.code().unwrap(), String::from_utf8_lossy(&out.stderr).into_owned(), line)
}

/// The fix is in another file than the error, so the file that failed stays as it was.
#[test]
fn a_build_that_compiled_what_failed_takes_the_mark_away_and_one_that_did_not_leaves_it() {
    let (at, game) = tracked("mark-cleared");
    let lib = format!("pub mod part;\n{GAME_LIB}");
    at.write("game/src/part.rs", "");
    at.write("game/src/lib.rs", &lib);
    at.write("game/tests/meets.rs", "#[test]\nfn meets() {\n    assert_eq!(game::part::two(), 2);\n}\n");
    let marks = || Markers::of(&at.env).read(now_ms()).len();

    let (exit, said, _) = build(&at, &["check", "--test", "meets"]);
    assert_eq!((exit, marks()), (101, 1), "{said}");
    at.write("game/src/part.rs", "pub fn two() -> u32 {\n    3\n}\n");
    let (exit, said, _) = build(&at, &["check", "--lib"]);
    assert_eq!((exit, marks()), (0, 1), "the library says nothing of the test: {said}");
    let (exit, said, _) = build(&at, &["test", "--test", "meets"]);
    assert_eq!((exit, marks()), (101, 0), "it compiled, and then its test failed: {said}");

    at.write("game/src/lib.rs", &lib.replace("    1\n}", "    part::later()\n}"));
    let (exit, said, _) = build(&at, &["check", "--lib"]);
    assert_eq!((exit, marks()), (101, 1), "{said}");
    at.write("game/src/part.rs", "pub fn two() -> u32 {\n    2\n}\n\npub fn later() -> u32 {\n    1\n}\n");
    let (exit, said, _) = build(&at, &["check", "--lib"]);
    assert_eq!((exit, marks()), (0, 0), "{said}");

    let turns = TurnStore { dir: state_dir(&at.env, None), uid: None, dry_run: false };
    let passed = last_compiled(&read_checks(&turns, &long(&game), &at.env), &long(&game));
    assert!(passed.is_some_and(|at| now_ms() - at < PATIENCE.as_millis() as i64), "the pass dates a later break: {passed:?}");
}

#[test]
fn a_build_of_the_sources_that_just_failed_does_not_start_and_one_after_an_edit_does() {
    let (at, _) = tracked("known-break");
    at.write("game/src/lib.rs", &GAME_LIB.replace("    1\n}", "    later()\n}"));

    let (exit, said, line) = build(&at, &["build", "--message-format", "short"]);
    assert_eq!((exit, line["known_break"].as_bool()), (101, None), "{said}");
    let marks = Markers::of(&at.env).read(now_ms());
    assert!(marks.len() == 1 && marks[0].error.contains("E0425"), "{marks:?}\n{said}");

    let (exit, said, line) = build(&at, &["test", "--lib", "--no-run"]);
    assert_eq!((exit, line["known_break"].as_bool()), (101, Some(true)), "{said}");
    assert!(said.contains("not compiled") && said.contains("E0425") && line["compile_start"].is_null(), "{said}");

    // A file no module reaches, as another writer adds one, changes nothing cargo reads.
    at.write("game/src/stray.rs", "pub fn stray() {}\n");
    let (_, said, line) = build(&at, &["build"]);
    assert_eq!(line["known_break"].as_bool(), Some(true), "{said}");

    // A source written while the failing compile ran, as a shell may, is newer than what failed.
    let records = at.names_in("slots/known-breaks");
    let record: Value = serde_json::from_str(&std::fs::read_to_string(at.path(&format!("slots/known-breaks/{}", records[0]))).unwrap()).unwrap();
    let during = UNIX_EPOCH + Duration::from_millis(record["at"].as_u64().unwrap() + 1);
    std::fs::File::options().write(true).open(at.path("game/src/lib.rs")).unwrap().set_modified(during).unwrap();
    let (exit, said, line) = build(&at, &["build"]);
    assert_eq!((exit, line["known_break"].as_bool()), (101, None), "{said}");

    let (_, said, line) = build(&at, &["build", "--release"]);
    assert_eq!(line["known_break"].as_bool(), None, "other flags may compile other code: {said}");

    // Another writer's build waits for the broken source to be written instead of ending with its error.
    let mut other = at.rust(&long(&at.path("game")), &["build"]).env("CLAUDE_KIT_BUILD_WRITER", "s|b").stderr(Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(other.try_wait().unwrap(), None, "it ended while the crate was broken");
    at.write("game/src/lib.rs", &format!("{}\npub fn later() -> u32 {{\n    1\n}}\n", GAME_LIB.replace("    1\n}", "    later()\n}")));
    let ran = other.wait_with_output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert!(String::from_utf8_lossy(&ran.stderr).contains("waits for it to be written"), "{}", String::from_utf8_lossy(&ran.stderr));
}
