//! With the `edits_first` switch on, a waiting edit goes before a queued build of its crate, and a queued build of a crate
//! that does not compile holds for its fix (KIT-T2529). Off, the build keeps the order of KIT-D236.

mod support;

use std::thread;
use std::time::Duration;

use kit_broker::slots::iso_time::iso_string;
use kit_broker::slots::admitted_edit::{mark_tree, message_mark, unmark_call};
use kit_broker::slots::slot_write::ticket_name;
use kit_broker::slots::tree_hold::Tree;
use kit_broker::slots::write_window::{kind, open_window, settle_windows, Place};
use kit_build::edits_first::note_failed_build;
use kit_build::machine::{now_ms, Machine, Seen};
use kit_build::queue::{acquire, Request, Waiting};
use kit_build::window_gate::{StartGate, START_WAIT_MS};
use kit_store::tool_writes::hash_of;
use serde_json::{json, Value};
use support::{until, Fixture};

const SECOND: i64 = 1000;

struct Game {
    at: Fixture,
    crate_dir: String,
    lib: String,
    other: String,
    asked: i64,
}

impl Game {
    fn new(name: &str) -> Game {
        let at = Fixture::new(name, 4);
        let lib = at.write("game/src/lib.rs", "broken");
        let other = at.write("game/src/other.rs", "as it was");
        let crate_dir = at.path("game");
        Game { at, crate_dir, lib, other, asked: now_ms() - SECOND }
    }

    fn place(&self) -> Place<'_> {
        Place { cwd: &self.crate_dir, env: &self.at.env }
    }

    /// An edit of `file` by `writer` waits, as the edit guard records it.
    fn waits(&self, file: &str, writer: &str) {
        open_window(file, writer, 120, kind::REFUSED, now_ms(), self.place()).unwrap();
    }

    fn lands(&self, file: &str, writer: &str) {
        settle_windows(file, writer, 30, now_ms(), self.place()).unwrap();
    }

    fn marks_broken(&self) {
        let now = iso_string(now_ms());
        let file = self.lib.replace('\\', "/");
        let mark = json!({ "crate": self.crate_dir, "since": now, "checkedAt": now, "file": file, "hash": hash_of(b"broken"), "told": [] });
        self.at.write("slots/broken-crates/x.json", &mark.to_string());
    }

    /// The start gate of a build of the crate by `s|a`, asked before every edit here.
    fn gate<'a>(&self, scope: &'a [&'a str], on: bool) -> StartGate<'a> {
        StartGate::new(scope, "s|a", self.asked, START_WAIT_MS, 0).edits_first(on)
    }

    fn starts(&self, gate: &mut StartGate, now: i64) -> bool {
        gate.window(now, self.place()).unwrap().is_none()
    }
}

#[test]
fn with_the_switch_off_an_edit_begun_after_the_build_asked_holds_nothing() {
    let game = Game::new("off");
    game.marks_broken();
    game.waits(&game.other, "s|b");
    let scope = [game.crate_dir.as_str()];
    assert!(game.starts(&mut game.gate(&scope, false), now_ms()));
}

#[test]
fn a_queued_build_lets_one_round_of_waiting_edits_through() {
    let game = Game::new("turn");
    let scope = [game.crate_dir.as_str()];
    let mut gate = game.gate(&scope, true);
    assert!(game.starts(&mut gate, now_ms()), "no edit waits");
    game.waits(&game.other, "s|b");
    assert!(!game.starts(&mut gate, now_ms()), "the waiting edit goes first");
    game.lands(&game.other, "s|b");
    assert!(game.starts(&mut gate, now_ms()), "it landed");
    game.waits(&game.lib, "s|c");
    assert!(game.starts(&mut gate, now_ms()), "one turn: an edit that begins later does not hold the build again");
}

/// KIT-T2716: each message marks its crates anew, so a build that waits for every mark could wait as long as anyone edits.
#[test]
fn edits_that_keep_coming_hold_a_build_for_a_short_time_only() {
    let game = Game::new("marks-cap");
    let scope = [game.crate_dir.as_str()];
    let mut gate = game.gate(&scope, false);
    let now = now_ms();
    let marked = |message: &str, at: i64| mark_tree(&Tree { root: game.crate_dir.clone(), recursive: true }, "s|b", &message_mark(message), at, game.place()).unwrap();
    marked("m1", now);
    assert!(!game.starts(&mut gate, now), "an edit is landing");
    marked("m2", now + 20 * SECOND);
    assert!(!game.starts(&mut gate, now + 29 * SECOND));
    assert!(game.starts(&mut gate, now + 31 * SECOND));
    marked("m3", now + 32 * SECOND);
    assert!(game.starts(&mut gate, now + 33 * SECOND), "the time is not given twice");
}

/// Only time with an edit under way counts, so one that comes long after another landed is waited for too.
#[test]
fn the_time_between_two_edits_is_not_taken_from_the_allowance() {
    let game = Game::new("marks-gap");
    let scope = [game.crate_dir.as_str()];
    let mut gate = game.gate(&scope, false);
    let now = now_ms();
    let call = message_mark("m");
    let marked = |at: i64| mark_tree(&Tree { root: game.crate_dir.clone(), recursive: true }, "s|b", &call, at, game.place()).unwrap();
    marked(now);
    assert!(!game.starts(&mut gate, now));
    unmark_call(&call, game.place());
    assert!(game.starts(&mut gate, now + 2 * SECOND));
    marked(now + 40 * SECOND);
    assert!(!game.starts(&mut gate, now + 40 * SECOND));
    assert!(!game.starts(&mut gate, now + 67 * SECOND));
    assert!(game.starts(&mut gate, now + 69 * SECOND), "28 s and the 2 s before");
}

#[test]
fn a_turn_whose_edit_never_lands_ends() {
    let game = Game::new("turn-cap");
    game.waits(&game.other, "s|a");
    let scope = [game.crate_dir.as_str()];
    let mut gate = game.gate(&scope, true);
    let now = now_ms();
    assert!(!game.starts(&mut gate, now), "the builder's own edit waits too");
    assert!(!game.starts(&mut gate, now + 29 * SECOND));
    assert!(game.starts(&mut gate, now + 31 * SECOND));
}

#[test]
fn a_build_of_a_broken_crate_holds_until_an_edit_lands_in_it() {
    let game = Game::new("broken");
    game.marks_broken();
    let scope = [game.crate_dir.as_str()];
    let mut gate = game.gate(&scope, true);
    assert!(!game.starts(&mut gate, now_ms()), "nothing has landed since the failure");
    assert!(!game.starts(&mut gate, now_ms()));
    thread::sleep(Duration::from_millis(50));
    game.at.write("game/src/other.rs", "a fix in a file the first error does not name");
    assert!(game.starts(&mut gate, now_ms()), "an edit landed in the crate");
}

/// The edit guard lets a fix land the moment the failed build ends; the mark is written after that, and hashes the fixed file.
#[test]
fn a_fix_that_landed_before_the_mark_was_written_counts() {
    let game = Game::new("late-mark");
    note_failed_build(std::slice::from_ref(&game.crate_dir), now_ms(), game.place());
    thread::sleep(Duration::from_millis(50));
    game.at.write("game/src/lib.rs", "fixed");
    thread::sleep(Duration::from_millis(50));
    let now = iso_string(now_ms());
    let mark = json!({ "crate": game.crate_dir, "since": now, "checkedAt": now, "file": game.lib.replace('\\', "/"), "hash": hash_of(b"fixed"), "told": [] });
    game.at.write("slots/broken-crates/x.json", &mark.to_string());
    let scope = [game.crate_dir.as_str()];
    assert!(game.starts(&mut game.gate(&scope, true), now_ms()));
}

#[test]
fn every_waiting_edit_of_a_broken_crate_goes_before_the_build() {
    let game = Game::new("broken-edits");
    game.marks_broken();
    let scope = [game.crate_dir.as_str()];
    let mut gate = game.gate(&scope, true);
    for writer in ["s|b", "s|a"] {
        game.waits(&game.other, writer);
        assert!(!game.starts(&mut gate, now_ms()), "{writer}");
        thread::sleep(Duration::from_millis(50));
        game.at.write("game/src/other.rs", writer);
        game.lands(&game.other, writer);
        assert!(game.starts(&mut gate, now_ms()), "{writer} landed");
    }
}

#[test]
fn a_broken_crate_nobody_fixes_is_built_again_after_the_hold() {
    let game = Game::new("broken-cap");
    game.marks_broken();
    let scope = [game.crate_dir.as_str()];
    let mut gate = game.gate(&scope, true);
    let now = now_ms();
    assert!(!game.starts(&mut gate, now + 80 * SECOND));
    assert!(game.starts(&mut gate, now + 91 * SECOND));
}

#[derive(Default)]
struct Told(usize);

impl Waiting for Told {
    fn gives_up(&mut self, _: &Seen, _: i64) -> bool {
        false
    }

    fn parked(&mut self, _: &Value) {
        self.0 += 1;
    }
}

#[test]
fn a_queued_build_that_yields_says_so_on_its_ticket_and_starts_after_the_edit_lands() {
    let game = Game::new("queued");
    game.at.write("budget.json", r#"{"edits_first":"on"}"#);
    game.waits(&game.other, "s|b");
    let machine = Machine::new(&game.at.env, "D:/fixture").unwrap();
    let meta = json!({ "scope": [game.crate_dir], "targetDir": game.at.path("target"), "writer": "s|a" }).as_object().unwrap().clone();
    thread::scope(|scope| {
        let lands = scope.spawn(|| {
            let yields = |name: &String| std::fs::read_to_string(game.at.path(&format!("slots/queue/{name}"))).is_ok_and(|text| text.contains("\"yieldsToEdits\":true"));
            until("the build says it yields", || game.at.tickets().iter().any(yields));
            thread::sleep(Duration::from_millis(600));
            assert!(game.at.holds().is_empty(), "it held nothing meanwhile");
            game.lands(&game.other, "s|b");
            now_ms()
        });
        let mut told = Told::default();
        let request = Request { ticket: ticket_name(now_ms()), label: "rust", jobs: 4, meta, park_cap_ms: START_WAIT_MS, quiet_ms: 0 };
        let out = acquire(&machine, request, &mut told).unwrap();
        assert!(out.slot.expect("its turn").taken_ms >= lands.join().unwrap());
        assert_eq!(told.0, 1);
    });
}
