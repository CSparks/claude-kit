//! A build granted while a message's edit is on its way gives its cores back, so the edit is not held by the build that
//! waits for it (KIT-T2592).
#![cfg(windows)]

mod support;

use std::process::Stdio;
use std::thread::sleep;
use std::time::Duration;

use kit_broker::slots::admitted_edit::{mark, mark_tree, message_mark, unmark, unmark_call};
use kit_broker::slots::slot_write::ticket_name;
use kit_broker::slots::tree_hold::Tree;
use kit_broker::slots::write_window::Place;
use kit_build::machine::{now_ms, Machine, Seen};
use kit_build::queue::{acquire, Request, Waiting};
use kit_build::window_gate::{MOST_ON_MARKS_MS, QUIET_MS, START_WAIT_MS};
use serde_json::{json, Value};
use support::{until, Fixture};

/// KIT-T2716: a mark that stays is waited for once, not again at the grant and with the cores held.
#[test]
fn a_message_that_never_ends_holds_a_build_for_one_allowance_over_all_its_turns() {
    /// What the queue, the compile and a busy machine may add.
    const LATE_MS: i64 = 20_000;
    let at = Fixture::new("message-stays", 4);
    let game = kit_base::jspath::realpath(&at.game()).expect("a real path");
    let place = Place { cwd: &game, env: &at.env };
    mark_tree(&Tree { root: game.clone(), recursive: true }, "s|one", &message_mark("m1"), now_ms(), place).unwrap();
    let asked = now_ms();
    let ran = at.rust(&game, &["build"]).env("CLAUDE_KIT_BUILD_WRITER", "s|a").env("CLAUDE_KIT_BUILD_MAX_WAIT_S", "5").output().unwrap();
    let took = now_ms() - asked;
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert!(String::from_utf8_lossy(&ran.stderr).contains("starting although edits of one message are still landing"));
    assert!((MOST_ON_MARKS_MS..MOST_ON_MARKS_MS + LATE_MS).contains(&took), "{took} ms: {}", String::from_utf8_lossy(&ran.stderr));
}

const ALLOWED_MS: i64 = 1_500;
/// How long the cores are held by another, well over the allowance.
const HELD: Duration = Duration::from_millis(3_500);

struct Patient;

impl Waiting for Patient {
    fn gives_up(&mut self, _: &Seen, _: i64) -> bool {
        false
    }

    fn parked(&mut self, _: &Value) {}

    fn marks_left_ms(&self) -> i64 {
        ALLOWED_MS
    }
}

/// A wait for cores is no wait for the edit, so the build still lets the message land once they are free.
#[test]
fn a_build_that_queued_long_behind_another_still_waits_for_the_message() {
    let at = Fixture::new("message-queued", 4);
    let dir = at.path("src");
    std::fs::create_dir_all(&dir).unwrap();
    let place = Place { cwd: &dir, env: &at.env };
    mark_tree(&Tree { root: dir.clone(), recursive: true }, "s|one", &message_mark("m1"), now_ms(), place).unwrap();
    let hold = at.hold("0", 4, "D:/other");
    let after = std::thread::scope(|scope| {
        let build = scope.spawn(|| {
            let machine = Machine::new(&at.env, "D:/fixture").unwrap();
            let meta = json!({ "scope": [dir], "targetDir": "D:/target", "writer": "s|a" }).as_object().unwrap().clone();
            let request = Request { ticket: ticket_name(now_ms()), label: "rust", jobs: 4, meta, park_cap_ms: START_WAIT_MS, quiet_ms: 0 };
            acquire(&machine, request, &mut Patient).unwrap().slot.expect("its turn").taken_ms
        });
        until("the build queues", || at.tickets().len() == 1);
        sleep(HELD);
        let freed = now_ms();
        std::fs::remove_file(hold).unwrap();
        build.join().unwrap() - freed
    });
    assert!(after >= ALLOWED_MS, "{after} ms");
}

#[test]
fn a_build_granted_over_a_mark_holds_nothing_until_the_edit_is_in() {
    let at = Fixture::new("message-marks", 4);
    let game = kit_base::jspath::realpath(&at.game()).expect("a real path");
    let file = format!("{game}/src/lib.rs");
    let place = Place { cwd: &game, env: &at.env };
    let crate_tree = Tree { root: game.clone(), recursive: true };
    let message = message_mark("m1");
    mark(&file, "s|one", now_ms(), place).unwrap();
    let mut build = at.rust(&game, &["build"]).env("CLAUDE_KIT_BUILD_WRITER", "s|a").stderr(Stdio::piped()).spawn().unwrap();
    sleep(Duration::from_secs(3));
    // The quiet time that follows ignores new marks, so the grant comes while the next one stands.
    unmark(&file, "s|one", place);
    sleep(Duration::from_secs(2));
    mark_tree(&crate_tree, "s|one", &message, now_ms(), place).unwrap();
    sleep(Duration::from_millis(QUIET_MS as u64 + 3_000));
    assert_eq!(build.try_wait().unwrap(), None, "it compiled while the message was on its way");
    assert_eq!(at.holds(), Vec::<String>::new(), "the message's next edit would wait for this hold");
    unmark_call(&message, place);
    let ran = build.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success() && said.contains("gives its cores back"), "{said}");
}
