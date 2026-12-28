//! One compile for several queued builds, whose sources stay closed until the last of them has started.
#![cfg(windows)]

mod support;

use std::path::Path;
use std::process::{Child, Output, Stdio};

use kit_broker::slots::build_slot_store::live_holds;
use kit_broker::slots::build_write_hold::{build_hold_conflict, HoldContext};
use kit_broker::slots::write_window::{kind, open_window, Place};
use kit_build::align::read_json;
use kit_build::machine::{now_ms, Machine};
use kit_build::round::{is_on_turn, tidy, Round};
use kit_build::share::Share;
use serde_json::{json, Map, Value};
use support::{kit_root, until, Fixture, GAME_LIB};

/// A library whose test takes a while, so a build is seen between its compile and its end.
const SLOW_TEST: &str = "std::thread::sleep(std::time::Duration::from_millis(1500));\n        assert_eq!(super::one(), 1);";

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn compiles(output: &Output) -> bool {
    text(output).contains("Compiling game")
}

struct Game {
    at: Fixture,
    dir: String,
    lib: String,
}

impl Game {
    fn new(name: &str) -> Game {
        let at = Fixture::new(name, 4);
        let dir = at.game();
        let lib = at.write("game/src/lib.rs", &GAME_LIB.replace("assert_eq!(super::one(), 1);", SLOW_TEST));
        Game { at, dir, lib }
    }

    fn asks(&self, writer: &str, args: &[&str]) -> Child {
        let queued = self.at.tickets().len();
        let child = self.at.rust(&self.dir, args).env("CLAUDE_KIT_BUILD_WRITER", writer).stderr(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        until("the build queues", || self.at.tickets().len() > queued);
        child
    }

    /// The build that keeps an edit of `file` out, as the edit gate asks it: a round before any member's own hold.
    fn holder(&self, file: &str) -> Option<Value> {
        let place = HoldContext { cwd: &self.dir, env: &self.at.env, kit_root: &kit_root(), now_ms: now_ms(), unreachable: &|_| false };
        self.round().filter(|_| build_hold_conflict(file, "s|editor", None, place).unwrap().is_some()).or_else(|| build_hold_conflict(file, "s|editor", None, place).unwrap())
    }

    fn round(&self) -> Option<Value> {
        live_holds(&self.at.path("slots"), now_ms()).unwrap().into_iter().find(|hold| !hold["round"].is_null())
    }
}

/// Two library runs in the queue and an edit sent once the first tests: the second's output, and the first's.
fn two_library_runs(name: &str, budget: &str) -> (Output, Output) {
    let game = Game::new(name);
    game.at.write("budget.json", budget);
    let blocker = game.at.hold("other", 1, &game.at.path("game/target"));
    let first = game.asks("s|a", &["test", "--lib"]);
    let second = game.asks("s|b", &["test", "--lib"]);
    std::fs::remove_file(blocker).unwrap();
    until("the first build tests", || !game.at.holds().is_empty() && live_holds(&game.at.path("slots"), now_ms()).unwrap().iter().any(|hold| hold["phase"] == "running"));
    until("the edit may land", || game.holder(&game.lib).is_none());
    std::fs::write(&game.lib, std::fs::read_to_string(&game.lib).unwrap() + "\npub fn two() -> u32 {\n    2\n}\n").unwrap();
    let (first, second) = (first.wait_with_output().unwrap(), second.wait_with_output().unwrap());
    assert!(first.status.success() && second.status.success(), "{}{}", text(&first), text(&second));
    assert!(compiles(&first), "{}", text(&first));
    assert!(game.at.holds().is_empty() && game.at.tickets().is_empty());
    (first, second)
}

#[test]
fn a_second_library_run_compiles_nothing_when_an_edit_was_sent_in_between() {
    let (first, second) = two_library_runs("round-on", "{}");
    assert!(!compiles(&second), "{}", text(&second));
    assert!(!text(&first).contains("[build-round]"), "the first build's own command is the compile");
    assert!(second.stdout.windows(b"1 passed".len()).any(|seen| seen == b"1 passed"));
}

#[test]
fn with_the_round_off_the_second_library_run_compiles_the_edit() {
    let (_, second) = two_library_runs("round-off", r#"{ "round": "off" }"#);
    assert!(compiles(&second), "{}", text(&second));
}

#[test]
fn one_compile_serves_a_library_run_and_two_test_files() {
    let game = Game::new("round-files");
    let blocker = game.at.hold("other", 1, &game.at.path("game/target"));
    let lib = game.asks("s|a", &["test", "--lib"]);
    let aim = game.asks("s|b", &["test", "--test", "aim"]);
    let kick = game.asks("s|c", &["test", "--test=kick", "--", "--nocapture"]);
    std::fs::remove_file(blocker).unwrap();
    let ran: Vec<Output> = [lib, aim, kick].into_iter().map(|run| run.wait_with_output().unwrap()).collect();
    for run in &ran {
        assert!(run.status.success() && !compiles(run), "{}", text(run));
    }
    let log = std::fs::read_to_string(game.at.path("game/target/broker/merged-build.log")).unwrap();
    assert!(log.contains("Compiling game") && log.contains("tests\\aim.rs") && log.contains("tests\\kick.rs"), "{log}");
}

#[test]
fn a_failed_compile_ends_the_round_at_once() {
    let game = Game::new("round-fails");
    game.at.write("game/tests/kick.rs", "#[test]\nfn kicks() {\n    let one: &str = game::one();\n}\n");
    let blocker = game.at.hold("other", 1, &game.at.path("game/target"));
    let aim = game.asks("s|a", &["test", "--test", "aim"]);
    let kick = game.asks("s|b", &["test", "--test", "kick"]);
    std::fs::remove_file(blocker).unwrap();
    let (aim, kick) = (aim.wait_with_output().unwrap(), kick.wait_with_output().unwrap());
    assert!(aim.status.success() && text(&aim).contains("[build-round]"), "{}", text(&aim));
    assert!(!text(&aim).contains("mismatched types"), "another's fault is not its own: {}", text(&aim));
    assert!(!kick.status.success() && text(&kick).contains("mismatched types"), "{}", text(&kick));
    assert!(game.at.holds().is_empty());
}

/// Builds that queue together with a crate that does not compile, and the output of each.
fn all_fail_after_one_shared_compile(name: &str, file: &str, calls: [&[&str]; 3]) {
    const BROKEN: &str = "pub fn broken() -> u32 {\n    \"one\"\n}\n";
    let game = Game::new(name);
    let whole = std::fs::read_to_string(game.at.path(file)).unwrap();
    game.at.write(file, &(whole + BROKEN));
    let blocker = game.at.hold("other", 1, &game.at.path("game/target"));
    let queued: Vec<Child> = calls.into_iter().zip(["s|a", "s|b", "s|c"]).map(|(args, writer)| game.asks(writer, args)).collect();
    std::fs::remove_file(blocker).unwrap();
    let ran: Vec<Output> = queued.into_iter().map(|run| run.wait_with_output().unwrap()).collect();
    for run in &ran {
        assert!(run.status.code() == Some(101) && text(run).contains("mismatched types"), "each is told of the fault by its own cargo: {}", text(run));
    }
    let shared = ran.iter().filter(|run| text(run).contains("[build-round]")).count();
    assert_eq!(shared, 1, "a build whose shared compile failed shares with nobody again");
}

#[test]
fn a_library_that_does_not_compile_is_compiled_together_once() {
    all_fail_after_one_shared_compile("round-broken", "game/src/lib.rs", [&["test", "--test", "aim"], &["test", "--test", "kick"], &["test", "--lib"]]);
}

#[test]
fn a_shared_build_goes_on_past_the_first_fault() {
    let game = Game::new("round-goes-on");
    game.at.write("game/src/bin/a.rs", "fn main() {\n    let one: &str = 1;\n}\n");
    game.at.write("game/src/bin/b.rs", "fn main() {}\n");
    let blocker = game.at.hold("other", 1, &game.at.path("game/target"));
    let (a, b) = (game.asks("s|a", &["build", "--bin", "a"]), game.asks("s|b", &["build", "--bin", "b"]));
    std::fs::remove_file(blocker).unwrap();
    let (a, b) = (a.wait_with_output().unwrap(), b.wait_with_output().unwrap());
    assert!(!a.status.success() && b.status.success());
    let log = std::fs::read_to_string(game.at.path("game/target/broker/merged-build.log")).unwrap();
    assert!(log.contains("mismatched types") && !log.contains("unexpected argument"), "{log}");
    assert!(!compiles(&b), "all that compiles was compiled together: {}", text(&b));
}

/// Tickets of this process in one folder, all alive.
struct Line {
    at: Fixture,
    share: Share,
    own: Map<String, Value>,
}

impl Line {
    fn new(name: &str) -> Line {
        let at = Fixture::new(name, 4);
        let args = ["test", "--lib"].map(str::to_string);
        let share = Share::of(&args, "test", "D:/game", "D:/game/target", &at.env).unwrap();
        let own = json!({ "scope": ["D:/game/src", "!D:/game/tests"], "scopeVia": { "D:/game/src": "game" }, "targetDir": "D:/game/target" });
        let mut own = own.as_object().unwrap().clone();
        share.mark(&mut own);
        Line { at, share, own }
    }

    fn machine(&self) -> Machine<'_> {
        Machine::new(&self.at.env, "D:/game").unwrap()
    }

    /// A ticket of the live process `pid`, which asked `ago` milliseconds back.
    fn queue(&self, name: &str, pid: u32, ago: i64, scope: &[&str]) {
        let mut ticket = self.own.clone();
        let more = json!({ "pid": pid, "host": kit_broker::lock::hostname(), "ts": kit_broker::slots::iso_time::iso_string(now_ms() - ago), "scope": scope, "jobs": 1, "writer": format!("s|{name}") });
        ticket.extend(more.as_object().unwrap().clone());
        self.at.write(&format!("slots/queue/{name}"), &Value::Object(ticket).to_string());
    }

    fn open(&self) -> Option<Round> {
        Round::open(&self.machine(), "001", &self.share, &self.own).unwrap().map(|(round, _)| round)
    }

    fn record(&self) -> Option<Value> {
        read_json(Path::new(&self.at.path("slots/slot-001-round")))
    }

    fn tidy(&self, later_ms: i64) {
        let seen = self.machine().look().unwrap();
        tidy(&self.at.path("slots"), &seen.holds, &seen.tickets, now_ms() + later_ms);
    }
}

#[test]
fn the_record_names_the_build_as_every_hold_does_and_is_one_core_and_no_folder_lock() {
    let line = Line::new("round-record");
    line.queue("002", std::process::id(), 0, &["D:/game/src", "D:/game/tests/aim.rs"]);
    let _round = line.open().unwrap();
    let record = line.record().unwrap();
    assert_eq!((&record["label"], &record["cwd"], &record["writer"]), (&json!("cargo test --no-run --lib"), &json!("D:/game"), &json!("round|001")));
    assert!(!record["by"].as_str().unwrap().is_empty());
    assert_eq!(record["scope"], json!(["D:/game/src", "D:/game/tests/aim.rs"]), "a path one of them compiles is no longer marked as not compiled");
    let seen = line.machine().look().unwrap();
    let ticket = json!({ "name": "9", "targetDir": "D:/game/target" });
    assert!(record["jobs"] == 1 && seen.lock_of(&ticket).is_none());
    assert!(seen.is_idle(&ticket, "9"), "a build outside the round waits until it is over");
    assert!(seen.readout().contains("the shared build held by pid"), "{}", seen.readout());
}

#[test]
fn a_round_that_cannot_be_opened_whole_leaves_no_record() {
    let line = Line::new("round-half-open");
    // Asked just now, so the leader looks for more after it wrote its record.
    line.queue(&kit_broker::slots::slot_write::ticket_name(now_ms()), std::process::id(), 0, &[]);
    let windows = line.at.path("slots/windows");
    std::thread::scope(|scope| {
        scope.spawn(|| {
            until("the record", || line.record().is_some());
            std::fs::rename(&windows, line.at.path("slots/gone")).unwrap();
            std::fs::write(&windows, "").unwrap();
        });
        assert!(Round::open(&line.machine(), "001", &line.share, &line.own).is_err());
    });
    assert_eq!(line.record(), None, "the sources would stay closed until this process ends");
}

#[test]
fn a_member_whose_round_is_gone_gets_no_place_in_it() {
    let line = Line::new("round-gone");
    line.queue("002", std::process::id(), 0, &[]);
    let mut round = line.open().unwrap();
    round.pass();
    let seen = line.machine().look().unwrap();
    let record = seen.holds.iter().find(|hold| is_on_turn(hold, "002")).unwrap();
    std::fs::remove_file(line.at.path("slots/slot-001-round")).unwrap();
    assert!(Round::claim(&line.machine(), "002", record).is_none(), "it has to wait for edits on their way like any build");
}

#[test]
fn the_next_member_owns_the_record_when_the_leader_is_done_and_the_last_deletes_it() {
    let line = Line::new("round-turns");
    let mut other = std::process::Command::new("cmd").args(["/c", "pause"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    line.queue("002", other.id(), 0, &[]);
    line.queue("003", std::process::id(), 0, &[]);
    let mut leader = line.open().unwrap();
    leader.pass();
    let record = line.record().unwrap();
    assert!(record["pid"] == other.id() && is_on_turn(&record, "002") && !is_on_turn(&record, "003"));
    line.tidy(9_000);
    assert_eq!(line.record().unwrap()["turn"], "002", "it still has time to take its turn");
    line.tidy(11_000);
    let mut record = line.record().unwrap();
    assert_eq!((&record["turn"], &record["pid"]), (&json!("003"), &json!(std::process::id())), "a silent member is passed over");
    record["name"] = "slot-001-round".into();
    let mut last = Round::claim(&line.machine(), "003", &record).unwrap();
    assert_eq!(line.record().unwrap()["claimed"], true);
    last.pass();
    assert_eq!(line.record(), None);
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn a_dead_member_and_a_passing_that_takes_too_long_open_the_sources() {
    let line = Line::new("round-dead");
    let mut gone = std::process::Command::new("cmd").args(["/c", "pause"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    line.queue("002", gone.id(), 0, &[]);
    line.queue("003", std::process::id(), 0, &[]);
    let mut leader = line.open().unwrap();
    gone.kill().unwrap();
    gone.wait().unwrap();
    leader.pass();
    assert_eq!(line.record().unwrap()["turn"], "003", "a member that ended is passed over at once");
    let record = json!({ "name": "slot-001-round", "round": "001", "turn": "003" });
    let _last = Round::claim(&line.machine(), "003", &record).unwrap();
    line.tidy(89_000);
    assert!(line.record().is_some());
    line.tidy(91_000);
    assert_eq!(line.record(), None);
}

#[test]
fn a_build_that_asked_after_a_waiting_edit_and_one_that_asked_after_the_start_are_left_out() {
    let line = Line::new("round-edit");
    let file = line.at.write("src/lib.rs", "");
    let dir = line.at.path("src");
    line.queue("002", std::process::id(), 5_000, &[&dir]);
    open_window(&file, "s|editor", 60, kind::REFUSED, now_ms() - 2_000, Place { cwd: &dir, env: &line.at.env }).unwrap();
    line.queue("003", std::process::id(), 0, &[&dir]);
    let mut round = line.open().unwrap();
    line.queue("004", std::process::id(), 0, &[]);
    assert_eq!(line.record().unwrap()["members"], json!(["001", "002"]));
    round.end();
    assert_eq!(line.record(), None);
    std::fs::remove_file(line.at.path("slots/queue/002")).unwrap();
    std::fs::remove_file(line.at.path("slots/queue/004")).unwrap();
    assert!(line.open().is_none() && line.record().is_none(), "nobody to share with");
}
