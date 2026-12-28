//! A build that is killed or interrupted leaves no cargo behind that compiles.
#![cfg(windows)]

mod support;

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Stdio};
use std::thread;
use std::time::Duration;

use kit_broker::slots::build_slot_store::live_holds;
use kit_build::machine::now_ms;
use support::{until, Fixture, GAME_LIB};
use windows_sys::Win32::System::Console::{GenerateConsoleCtrlEvent, CTRL_BREAK_EVENT};
use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

const SLOW_MS: u64 = 2500;

/// Rust source that writes `begun`, takes a while and writes `done`.
fn slow(at: &Fixture) -> String {
    let (begun, done) = (at.path("begun"), at.path("done"));
    format!("std::fs::write({begun:?}, \"\").unwrap();\n    std::thread::sleep(std::time::Duration::from_millis({SLOW_MS}));\n    std::fs::write({done:?}, \"\").unwrap();")
}

fn has(at: &Fixture, name: &str) -> bool {
    Path::new(&at.path(name)).exists()
}

fn start(at: &Fixture, game: &str, args: &[&str]) -> Child {
    at.rust(game, args).creation_flags(CREATE_NEW_PROCESS_GROUP).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap()
}

#[test]
fn a_killed_runner_takes_the_compile_with_it() {
    let at = Fixture::new("killed-compile", 4);
    let game = at.game();
    at.write("game/build.rs", &format!("fn main() {{\n    {}\n}}\n", slow(&at)));
    let mut run = start(&at, &game, &["build"]);
    until("the compile", || has(&at, "begun"));
    run.kill().unwrap();
    run.wait().unwrap();
    thread::sleep(Duration::from_millis(2 * SLOW_MS));
    assert!(!has(&at, "done"), "cargo went on with no hold on its folder");
}

#[test]
fn tests_that_run_outlive_a_killed_runner() {
    let at = Fixture::new("killed-tests", 4);
    let game = at.game();
    at.write("game/src/lib.rs", &GAME_LIB.replace("assert_eq!(super::one(), 1);", &slow(&at)));
    let mut run = start(&at, &game, &["test", "--lib"]);
    until("the tests", || has(&at, "begun"));
    until("the hold says so", || live_holds(&at.path("slots"), now_ms()).unwrap().iter().any(|hold| hold["phase"] == "running"));
    run.kill().unwrap();
    run.wait().unwrap();
    until("the tests end by themselves", || has(&at, "done"));
}

#[test]
fn tests_of_a_quiet_cargo_outlive_a_killed_runner_too() {
    let at = Fixture::new("killed-quiet", 4);
    let game = at.game();
    at.write("game/src/lib.rs", &GAME_LIB.replace("assert_eq!(super::one(), 1);", &slow(&at)));
    let mut run = start(&at, &game, &["test", "-q", "--lib"]);
    until("the tests", || has(&at, "begun"));
    run.kill().unwrap();
    run.wait().unwrap();
    until("the tests end by themselves", || has(&at, "done"));
}

#[test]
fn one_interrupt_during_the_shared_compile_stops_the_command() {
    let at = Fixture::new("interrupted", 4);
    let game = at.game();
    at.write("game/build.rs", &format!("fn main() {{\n    {}\n}}\n", slow(&at)));
    let blocker = at.hold("other", 1, &at.path("game/target"));
    let first = start(&at, &game, &["test", "--test", "aim"]);
    until("the first queues", || at.tickets().len() == 1);
    let mut second = start(&at, &game, &["test", "--test", "kick"]);
    until("the second queues", || at.tickets().len() == 2);
    std::fs::remove_file(blocker).unwrap();
    until("the shared compile", || has(&at, "begun"));
    second.kill().unwrap();
    second.wait().unwrap();
    std::fs::remove_file(at.path("begun")).unwrap();
    // SAFETY: plain numbers; the group is the first build's own.
    assert_ne!(unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, first.id()) }, 0, "this test has a console");
    let ended = first.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&ended.stderr);
    assert_eq!(ended.status.code(), Some(126), "{said}");
    assert!(said.contains("[build-round] this build first compiles for 1 queued build(s) too"), "{said}");
    assert!(!has(&at, "begun"), "cargo was started again: {said}");
    assert!(at.holds().is_empty());
}
