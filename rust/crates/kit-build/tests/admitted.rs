//! An edit the write guard let through before a build took its hold lands before that build's cargo starts.
#![cfg(windows)]

mod support;

use std::process::{Command, Stdio};
use std::time::Duration;

use kit_broker::slots::admitted_edit::{mark, marks_in, unmark, MARK_S};
use kit_broker::slots::iso_time::date_parse;
use kit_broker::slots::write_window::{kind, open_window, Place};
use kit_build::machine::now_ms;
use serde_json::{json, Value};
use support::{kit_root, until, Fixture};

const BUILDER: &str = "s|a";
const LANDS_AFTER: Duration = Duration::from_millis(1500);

/// The end line and the exit code of a library run that queued before `edits` was called and got its cores after it;
/// `lands` is called some time after the hold was written.
fn runs(at: &Fixture, edits: impl FnOnce(&str), lands: impl FnOnce(&str)) -> (Value, i32) {
    let file = at.path("game/src/lib.rs");
    let blocker = at.hold("other", 4, "D:/elsewhere");
    let mut run = at.rust(&at.path("game"), &["test", "--lib"]);
    let mut child = run.env("CLAUDE_KIT_BUILD_WRITER", BUILDER).stderr(Stdio::null()).stdout(Stdio::null()).spawn().unwrap();
    until("the build queues", || at.tickets().len() == 1);
    edits(&file);
    std::fs::remove_file(blocker).unwrap();
    until("it takes its hold", || !at.holds().is_empty());
    std::thread::sleep(LANDS_AFTER);
    lands(&file);
    let exit = child.wait().unwrap().code().unwrap();
    (at.log().into_iter().find(|line| line["event"] == "end").expect("an end line"), exit)
}

/// The edit was let through `on_its_way_ms` before the build took its hold.
fn compiles_after_the_edit_of(writer: &str, on_its_way_ms: i64) {
    let at = Fixture::new("admitted", 4);
    let game = at.game();
    let place = Place { cwd: &game, env: &at.env };
    let mut landed = 0;
    let (line, exit) = runs(
        &at,
        |file| mark(file, writer, now_ms() - on_its_way_ms, place).unwrap(),
        |file| {
            std::fs::write(file, support::GAME_LIB.replace("    1\n}", "    3\n}")).unwrap();
            landed = now_ms();
            unmark(file, writer, place);
        },
    );
    let started = date_parse(line["compile_start"].as_str().unwrap()).unwrap();
    assert!(started >= landed, "cargo started {} ms before the edit landed", landed - started);
    assert_eq!(exit, 101, "it compiled what the edit wrote");
    assert_eq!(line["edits_waited_for"][0]["writer"], writer);
    let waited = line["wait_by"]["admitted_edit"].as_i64().unwrap();
    assert!((1..MARK_S * 1000).contains(&waited), "{line}");
}

#[test]
fn an_ordinary_edit_admitted_before_the_hold_lands_before_the_compile_starts() {
    compiles_after_the_edit_of("s|b", 0);
}

#[test]
fn an_edit_that_needs_a_minute_to_land_is_still_waited_for() {
    compiles_after_the_edit_of("s|b", 60_000);
}

#[test]
fn the_builds_own_writers_admitted_edit_is_waited_for() {
    compiles_after_the_edit_of(BUILDER, 0);
}

#[test]
fn a_waiting_edit_does_not_hold_the_start() {
    let at = Fixture::new("waiting-edit", 4);
    let game = at.game();
    let place = Place { cwd: &game, env: &at.env };
    let (line, exit) = runs(&at, |file| drop(open_window(file, "s|b", 60, kind::REFUSED, now_ms(), place).unwrap()), |_| {});
    assert_eq!((exit, &line["edits_waited_for"], &line["wait_by"]["admitted_edit"]), (0, &json!([]), &json!(0)));
}

#[test]
fn a_mark_nobody_drops_holds_a_build_until_it_lapses() {
    const LEFT_MS: i64 = 4000;
    let at = Fixture::new("left-mark", 4);
    let game = at.game();
    let place = Place { cwd: &game, env: &at.env };
    let (line, exit) = runs(&at, |file| mark(file, "s|b", now_ms() - MARK_S * 1000 + LEFT_MS, place).unwrap(), |_| {});
    let waited = line["wait_by"]["admitted_edit"].as_i64().unwrap();
    assert_eq!(exit, 0);
    assert!((LEFT_MS / 2..=LEFT_MS + 500).contains(&waited), "{waited} ms");
    assert!(marks_in(&[&game], now_ms(), place).unwrap().is_empty());
}

#[test]
fn the_node_runner_ignores_an_admitted_mark() {
    let at = Fixture::new("node-mark", 4);
    let game = at.game();
    let place = Place { cwd: &game, env: &at.env };
    let file = at.path("game/src/lib.rs");
    mark(&file, "s|b", now_ms(), place).unwrap();
    let script = "const { waitOutWindows, windowFor } = await import('./scripts/broker/write-window.mjs');
const [scope, file] = process.argv.slice(1);
const { waitedMs, window } = waitOutWindows({ scope: [scope], writer: 's|a' });
console.log(JSON.stringify([waitedMs < 200, window, windowFor({ file })]));";
    let ran = Command::new("node").args(["--input-type=module", "-e", script, &game, &file]).current_dir(kit_root()).env_clear().envs(at.env.iter()).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "[true,null,null]", "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(marks_in(&[&game], now_ms(), place).unwrap().len(), 1, "and it leaves the mark alone");
}
