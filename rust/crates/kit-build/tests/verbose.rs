//! A cargo told to say more names each compiler call as it names the program it starts. The sources open at the program.
#![cfg(windows)]

mod support;

use std::process::Stdio;

use kit_broker::slots::iso_time::date_parse;
use serde_json::Value;
use support::{Fixture, GAME_LIB};

const COMPILE_MS: i64 = 1500;
const TEST_MS: i64 = 1500;

/// The end line of `args` in a crate whose compile and whose test each take a while, and how long after the start of the
/// compile, and before the end, its sources opened.
fn opened(name: &str, args: &[&str]) -> (Value, i64, i64) {
    let at = Fixture::new(name, 4);
    let game = at.game();
    at.write("game/build.rs", &format!("fn main() {{\n    std::thread::sleep(std::time::Duration::from_millis({COMPILE_MS}));\n}}\n"));
    at.write("game/src/lib.rs", &GAME_LIB.replace("assert_eq!(super::one(), 1);", &format!("std::thread::sleep(std::time::Duration::from_millis({TEST_MS}));")));
    at.rust(&game, args).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap();
    let line = at.log().into_iter().find(|line| line["event"] == "end").unwrap();
    let ms = |key: &str| date_parse(line[key].as_str().unwrap_or("")).unwrap_or_else(|| panic!("no {key}: {line}"));
    let (after, before) = (ms("doors_opened") - ms("compile_start"), ms("ts") - ms("doors_opened"));
    (line, after, before)
}

#[test]
fn a_verbose_run_keeps_its_sources_closed_until_all_is_compiled() {
    let (line, after, _) = opened("verbose-run", &["run", "-v"]);
    assert!(after >= COMPILE_MS, "opened {after} ms into the compile: {line}");
    assert_eq!(line["exit"], 7);
}

#[test]
fn a_verbose_test_opens_its_sources_when_the_tests_start() {
    let (line, after, before) = opened("verbose-test", &["test", "-v", "--lib"]);
    assert!(after >= COMPILE_MS && before >= TEST_MS, "opened {after} ms into the compile and {before} ms before the end: {line}");
}
