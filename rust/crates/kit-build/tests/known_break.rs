//! A library's failed compile marks its crate as the build ends, and a later build of the same sources ends without cargo.
#![cfg(windows)]

mod support;

use std::process::{Command, Stdio};
use std::time::{Duration, UNIX_EPOCH};

use hook_file_rules::broken_crates::Markers;
use kit_build::machine::now_ms;
use serde_json::Value;
use support::{Fixture, GAME_LIB};

/// The path as git names it, not in the temporary folder's short form.
fn long(path: &str) -> String {
    kit_base::jspath::realpath(path).expect("a real path")
}

/// The exit code, what was said and the end line of one build.
fn build(at: &Fixture, args: &[&str]) -> (i32, String, Value) {
    let out = at.rust(&long(&at.path("game")), args).env("CLAUDE_KIT_BUILD_WRITER", "s|a").output().unwrap();
    let line = at.log().into_iter().filter(|line| line["event"] == "end").last().expect("an end line");
    (out.status.code().unwrap(), String::from_utf8_lossy(&out.stderr).into_owned(), line)
}

#[test]
fn a_build_of_the_sources_that_just_failed_does_not_start_and_one_after_an_edit_does() {
    let at = Fixture::new("known-break", 4);
    let game = at.game();
    assert!(Command::new("git").args(["init", "-q"]).current_dir(&game).status().unwrap().success());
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
