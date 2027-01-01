//! The quiet time between the last earlier edit a build waited for and its start.
#![cfg(windows)]

mod support;

use std::cell::Cell;
use std::process::{Child, Output, Stdio};
use std::thread;
use std::time::Duration;

use kit_base::Env;
use kit_broker::slots::admitted_edit::{mark, unmark};
use kit_broker::slots::build_write_hold::{build_hold_conflict, HoldContext};
use kit_broker::slots::slot_write::ticket_name;
use kit_broker::slots::write_window::{hold_windows_in_flight, kind, open_window, settle_windows, Place};
use kit_build::machine::{now_ms, Machine, Seen};
use kit_build::queue::{acquire, Outcome, Request, Waiting};
use kit_build::window_gate::{QUIET_MS, START_WAIT_MS};
use serde_json::{json, Value};
use support::{until, Fixture, GAME_LIB};

const QUIET: i64 = 2_000;
/// What one poll of the queue may add, on a busy machine.
const LATE: i64 = 900;
/// How long after it asked the earlier edit lands.
const LANDS_AFTER: Duration = Duration::from_millis(300);
const EDITOR: &str = "s|editor";

/// Gives up after `limit_ms`, `None` to wait for ever.
struct Told {
    limit_ms: Option<i64>,
    begun: Option<i64>,
}

impl Waiting for Told {
    fn gives_up(&mut self, seen: &Seen, parked_ms: i64) -> bool {
        let begun = *self.begun.get_or_insert(seen.now_ms);
        self.limit_ms.is_some_and(|limit| seen.now_ms - begun - parked_ms >= limit)
    }

    fn parked(&mut self, _: &Value) {}
}

struct Edits {
    at: Fixture,
    dir: String,
    file: String,
    other: String,
}

impl Edits {
    fn new(name: &str) -> Edits {
        let at = Fixture::new(name, 4);
        let dir = at.path("src");
        let file = at.write("src/lib.rs", "");
        let other = at.write("src/other.rs", "");
        Edits { at, dir, file, other }
    }

    fn place(&self) -> Place<'_> {
        Place { cwd: &self.dir, env: &self.at.env }
    }

    /// An edit that waits, as the guard keeps it: under way from now on.
    fn begins(&self, file: &str) {
        open_window(file, EDITOR, 60, kind::REFUSED, now_ms(), self.place()).unwrap();
    }

    fn lands(&self, file: &str) -> i64 {
        let now = now_ms();
        hold_windows_in_flight(file, EDITOR, 240, now, self.place()).unwrap();
        settle_windows(file, EDITOR, 30, now, self.place()).unwrap();
        now
    }

    fn ask(&self, quiet_ms: i64, limit_ms: Option<i64>) -> Outcome {
        ask(&self.at.env, &self.dir, quiet_ms, limit_ms)
    }

    /// A build asked while `file`'s edit is under way; `then` is run once that landed, with the time it did.
    fn parked_build(&self, quiet_ms: i64, limit_ms: Option<i64>, then: impl FnOnce(i64)) -> (Outcome, i64, i64) {
        self.begins(&self.file);
        thread::scope(|scope| {
            let (env, dir) = (self.at.env.clone(), self.dir.clone());
            let build = scope.spawn(move || (ask(&env, &dir, quiet_ms, limit_ms), now_ms()));
            until("the build queues", || self.at.tickets().len() == 1);
            thread::sleep(LANDS_AFTER);
            let landed = self.lands(&self.file);
            then(landed);
            let (out, started) = build.join().unwrap();
            (out, landed, started)
        })
    }
}

fn ask(env: &Env, dir: &str, quiet_ms: i64, limit_ms: Option<i64>) -> Outcome {
    let machine = Machine::new(env, "D:/fixture").unwrap();
    let meta = json!({ "scope": [dir], "targetDir": "D:/target", "writer": "s|a" }).as_object().unwrap().clone();
    let request = Request { ticket: ticket_name(now_ms()), label: "rust", jobs: 4, meta, park_cap_ms: START_WAIT_MS, quiet_ms };
    acquire(&machine, request, &mut Told { limit_ms, begun: None }).unwrap()
}

/// Two writers' first edits are let through inside the quiet time and land after it would have ended; each message's next
/// edit is asked about once that has landed.
#[test]
fn marks_let_through_in_a_quiet_time_get_their_own_before_the_hold() {
    /// Longer than the guard takes to judge the next call of a message.
    const NEXT_JUDGED: Duration = Duration::from_millis(300);
    let edits = Edits::new("quiet-marks");
    let second = Cell::new(0);
    let (out, _, started) = edits.parked_build(QUIET, None, |_| {
        mark(&edits.file, "s|one", now_ms(), edits.place()).unwrap();
        mark(&edits.other, "s|two", now_ms(), edits.place()).unwrap();
        thread::sleep(Duration::from_millis(QUIET as u64) + NEXT_JUDGED);
        unmark(&edits.file, "s|one", edits.place());
        thread::sleep(NEXT_JUDGED);
        unmark(&edits.other, "s|two", edits.place());
        thread::sleep(NEXT_JUDGED);
        assert!(edits.at.holds().is_empty(), "a build holds, so each message's next edit waits");
        mark(&edits.other, "s|two", now_ms(), edits.place()).unwrap();
        thread::sleep(NEXT_JUDGED);
        unmark(&edits.other, "s|two", edits.place());
        second.set(now_ms());
    });
    assert!(out.slot.is_some() && started >= second.get(), "{} {:?}", started - second.get(), out.waited);
}

#[test]
fn a_build_starts_a_quiet_time_after_the_earlier_edit_it_waited_for_landed() {
    let edits = Edits::new("quiet-after");
    let (out, landed, started) = edits.parked_build(QUIET, None, |_| {});
    let after = started - landed;
    assert!(out.slot.is_some() && (QUIET..QUIET + LATE).contains(&after), "{after} {:?}", out.waited);
    assert!((QUIET - LATE..QUIET + LATE).contains(&out.waited.quiet), "{:?}", out.waited);
}

#[test]
fn with_no_quiet_time_the_build_starts_as_the_edit_lands() {
    let edits = Edits::new("quiet-none");
    let (out, landed, started) = edits.parked_build(0, None, |_| {});
    assert!(started - landed < LATE && out.waited.quiet == 0, "{} {:?}", started - landed, out.waited);
}

#[test]
fn a_build_with_no_earlier_edit_to_wait_for_has_no_quiet_time() {
    let edits = Edits::new("quiet-idle");
    edits.begins(&edits.file);
    edits.lands(&edits.file);
    let asked = now_ms();
    let out = edits.ask(QUIET, None);
    assert!(out.slot.is_some() && now_ms() - asked < QUIET && out.waited.quiet == 0, "{:?}", out.waited);
}

#[test]
fn an_edit_outside_the_scope_gives_no_quiet_time() {
    let edits = Edits::new("quiet-outside");
    edits.begins(&edits.at.write("elsewhere/lib.rs", ""));
    let asked = now_ms();
    let out = edits.ask(QUIET, None);
    assert!(out.slot.is_some() && now_ms() - asked < QUIET && out.waited.total() < LATE, "{:?}", out.waited);
}

#[test]
fn later_edits_land_in_the_quiet_time_and_do_not_extend_it() {
    let edits = Edits::new("quiet-later");
    let (out, landed, started) = edits.parked_build(QUIET, None, |_| {
        for file in [&edits.file, &edits.other, &edits.file, &edits.other] {
            thread::sleep(Duration::from_millis(400));
            edits.begins(file);
            thread::sleep(Duration::from_millis(100));
            edits.lands(file);
        }
        // One more is under way when the quiet time ends.
        edits.begins(&edits.other);
    });
    let after = started - landed;
    assert!(out.slot.is_some() && (QUIET..QUIET + LATE).contains(&after), "{after} {:?}", out.waited);
}

#[test]
fn an_edit_that_never_lands_gives_no_quiet_time() {
    let edits = Edits::new("quiet-stopped");
    edits.begins(&edits.file);
    thread::scope(|scope| {
        let (env, dir) = (edits.at.env.clone(), edits.dir.clone());
        let build = scope.spawn(move || ask(&env, &dir, QUIET, None));
        until("the build queues", || edits.at.tickets().len() == 1);
        thread::sleep(LANDS_AFTER);
        // What the guard does for a stopped turn: the window is over at once.
        open_window(&edits.file, EDITOR, 0, kind::REFUSED, now_ms(), edits.place()).unwrap();
        let out = build.join().unwrap();
        assert!(out.slot.is_some() && out.waited.quiet == 0, "{:?}", out.waited);
    });
}

#[test]
fn the_quiet_time_never_makes_a_build_give_up() {
    let edits = Edits::new("quiet-limit");
    let (out, landed, started) = edits.parked_build(60_000, Some(1_500), |_| {});
    assert!(out.slot.is_some(), "{:?}", out.waited);
    assert!(started - landed < 1_500 + LATE, "{}", started - landed);
}

const FOLLOW_UP: &str = "\n#[cfg(test)]\nmod follow {\n    #[test]\n    fn ran() {}\n}\n";

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

struct Game {
    at: Fixture,
    dir: String,
    lib: String,
}

impl Game {
    fn new(name: &str, budget: &str) -> Game {
        let at = Fixture::new(name, 4);
        let dir = at.game();
        let lib = at.path("game/src/lib.rs");
        at.write("budget.json", budget);
        Game { at, dir, lib }
    }

    fn place(&self) -> Place<'_> {
        Place { cwd: &self.dir, env: &self.at.env }
    }

    fn asks(&self, writer: &str) -> Child {
        let queued = self.at.tickets().len();
        let child = self.at.rust(&self.dir, &["test", "--lib"]).env("CLAUDE_KIT_BUILD_WRITER", writer).stderr(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        until("the build queues", || self.at.tickets().len() > queued);
        child
    }

    /// The same check sent twice by one writer, both waiting for an edit of the library.
    fn two_checks(&self) -> [Child; 2] {
        open_window(&self.lib, EDITOR, 60, kind::REFUSED, now_ms(), self.place()).unwrap();
        [1, 2].map(|queued| {
            let child = self.at.rust(&self.dir, &["check"]).env("CLAUDE_KIT_BUILD_WRITER", "s|a").stderr(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            until("the build queues", || self.at.tickets().len() == queued);
            child
        })
    }

    /// One edit of the library as the guard lets it through: once no build compiles the file.
    fn edits(&self, more: &str) {
        let place = || HoldContext { cwd: &self.dir, env: &self.at.env, kit_root: "", now_ms: now_ms(), unreachable: &|_| false };
        until("the edit may land", || build_hold_conflict(&self.lib, EDITOR, None, place()).unwrap().is_none());
        hold_windows_in_flight(&self.lib, EDITOR, 240, now_ms(), self.place()).unwrap();
        std::fs::write(&self.lib, std::fs::read_to_string(&self.lib).unwrap() + more).unwrap();
        settle_windows(&self.lib, EDITOR, 30, now_ms(), self.place()).unwrap();
    }

    /// A build parked on an edit, one more edit a few seconds after that landed, and then its writer's own build: the output of
    /// both builds.
    fn burst(&self) -> [Output; 2] {
        assert_eq!(std::fs::read_to_string(&self.lib).unwrap(), GAME_LIB);
        open_window(&self.lib, EDITOR, 60, kind::REFUSED, now_ms(), self.place()).unwrap();
        let waiter = self.asks("s|a");
        thread::sleep(Duration::from_secs(1));
        self.edits("\npub fn two() -> u32 {\n    2\n}\n");
        thread::sleep(Duration::from_secs(4));
        self.edits(FOLLOW_UP);
        let own = self.asks(EDITOR);
        [waiter, own].map(|build| build.wait_with_output().unwrap())
    }
}

fn ends(at: &Fixture) -> Vec<Value> {
    at.log().into_iter().filter(|line| line["event"] == "end").collect()
}

#[test]
fn an_edit_burst_after_a_build_is_compiled_once_and_the_log_says_what_the_build_waited() {
    let game = Game::new("quiet-burst", "{}");
    let ran = game.burst();
    for output in &ran {
        assert!(output.status.success(), "{}", said(output));
        assert!(String::from_utf8_lossy(&output.stdout).contains("follow::ran"), "the finished change: {}", said(output));
    }
    let compiled = ran.iter().filter(|output| said(output).contains("Compiling game")).count();
    assert_eq!(compiled, 1, "{}{}", said(&ran[0]), said(&ran[1]));
    let ends = ends(&game.at);
    let waits: Vec<i64> = ends.iter().filter_map(|line| line["wait_by"]["quiet"].as_i64()).filter(|ms| *ms > 0).collect();
    // The writer's own build, 4 s after the landing, ends the quiet time by taking the waiting one into its round.
    assert!(waits.len() == 1 && (2_000..QUIET_MS).contains(&waits[0]), "{ends:?}");
    let read = game.at.reader(&[]).output().unwrap();
    let read = String::from_utf8_lossy(&read.stdout).into_owned();
    assert!(read.contains("the quiet time after an edit"), "{read}");
}

#[test]
fn two_builds_that_waited_for_one_edit_share_one_compile_after_the_quiet_time() {
    let game = Game::new("quiet-shared", "{}");
    open_window(&game.lib, EDITOR, 60, kind::REFUSED, now_ms(), game.place()).unwrap();
    let builds = [game.asks("s|a"), game.asks("s|b")];
    thread::sleep(Duration::from_secs(1));
    game.edits("\npub fn two() -> u32 {\n    2\n}\n");
    let ran = builds.map(|build| build.wait_with_output().unwrap());
    assert!(ran.iter().all(|output| output.status.success()), "{}{}", said(&ran[0]), said(&ran[1]));
    let ends = ends(&game.at);
    assert!(ends.len() == 2 && ends.iter().all(|line| line["round"]["members"] == 2), "{ends:?}");
}

/// KIT-T2585: a build still in its quiet time joins the round of one that has nothing to wait for.
#[test]
fn a_build_in_its_quiet_time_joins_the_round_of_one_that_waits_for_nothing() {
    let game = Game::new("quiet-joins", "{}");
    open_window(&game.lib, EDITOR, 60, kind::REFUSED, now_ms(), game.place()).unwrap();
    let waiter = game.asks("s|a");
    thread::sleep(Duration::from_secs(1));
    game.edits("\npub fn two() -> u32 {\n    2\n}\n");
    thread::sleep(Duration::from_secs(2));
    let later = game.asks("s|b");
    let ran = [waiter, later].map(|build| build.wait_with_output().unwrap());
    assert!(ran.iter().all(|output| output.status.success()), "{}{}", said(&ran[0]), said(&ran[1]));
    let ends = ends(&game.at);
    assert!(ends.len() == 2 && ends.iter().all(|line| line["round"]["members"] == 2), "{ends:?}");
}

/// KIT-T2714: the same command sent again by the same writer compiles once with the waiting one. Each ends with the result,
/// so what stands behind the earlier one in a longer command still runs.
#[test]
fn a_writers_later_check_compiles_once_with_its_earlier_waiting_one() {
    let game = Game::new("quiet-replaced", "{}");
    let builds = game.two_checks();
    game.edits("\npub fn two() -> u32 {\n    2\n}\n");
    let ran = builds.map(|build| build.wait_with_output().unwrap());
    assert!(ran.iter().all(|output| output.status.success()), "{}{}", said(&ran[0]), said(&ran[1]));
    let ends = ends(&game.at);
    assert!(ends.len() == 2 && ends.iter().all(|line| line["round"]["members"] == 2), "{ends:?}");
}

#[test]
fn a_check_sent_twice_fails_for_both_with_the_compilers_error() {
    let game = Game::new("quiet-red", "{}");
    let builds = game.two_checks();
    game.edits("\npub fn two() -> u32 {\n    \"two\"\n}\n");
    for output in builds.map(|build| build.wait_with_output().unwrap()) {
        assert_eq!(output.status.code(), Some(101), "{}", said(&output));
        assert!(said(&output).contains("error[E0308]"), "{}", said(&output));
    }
}

#[test]
fn a_later_check_ends_well_when_its_earlier_one_is_killed() {
    let game = Game::new("quiet-killed", "{}");
    let [mut earlier, later] = game.two_checks();
    earlier.kill().unwrap();
    earlier.wait().unwrap();
    game.edits("\npub fn two() -> u32 {\n    2\n}\n");
    let ran = later.wait_with_output().unwrap();
    assert!(ran.status.success() && said(&ran).contains("Checking game"), "{}", said(&ran));
}

#[test]
fn with_the_quiet_time_off_the_parked_build_compiles_before_the_rest_of_the_burst() {
    let game = Game::new("quiet-off", r#"{ "quiet": "off" }"#);
    let ran = game.burst();
    let compiled = ran.iter().filter(|output| said(output).contains("Compiling game")).count();
    assert_eq!(compiled, 2, "{}{}", said(&ran[0]), said(&ran[1]));
    let ends = ends(&game.at);
    assert!(ends.len() == 2 && ends.iter().all(|line| line["wait_by"]["quiet"] == 0), "{ends:?}");
}
