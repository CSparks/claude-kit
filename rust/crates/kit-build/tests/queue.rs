//! The wait for cores, with the runner under scripts/broker in the same queue.

mod support;

use std::io::Write;
use std::process::Command;
use std::thread;
use std::time::Duration;

use kit_base::Env;
use kit_broker::slots::iso_time::iso_string;
use kit_broker::slots::slot_write::ticket_name;
use kit_broker::slots::write_window::{kind, open_window, settle_windows, Place};
use kit_build::long_hold::report_long_hold;
use kit_build::machine::{now_ms, Machine, Seen};
use kit_build::queue::{acquire, Outcome, Request, Waiting};
use kit_build::window_gate::{parked_on, START_WAIT_MS};
use kit_store::tool_writes::hash_of;
use serde_json::{json, Value};
use support::{kit_root, until, Fixture};

const HELD: Duration = Duration::from_millis(700);

#[derive(Default)]
struct Told {
    parked: Vec<String>,
    /// Ends the wait after this long, `None` to wait for ever.
    limit_ms: Option<i64>,
    begun: Option<i64>,
}

impl Waiting for Told {
    fn gives_up(&mut self, seen: &Seen, parked_ms: i64) -> bool {
        let begun = *self.begun.get_or_insert(seen.now_ms);
        self.limit_ms.is_some_and(|limit| seen.now_ms - begun - parked_ms >= limit)
    }

    fn parked(&mut self, window: &Value) {
        self.parked.push(window["file"].as_str().unwrap_or("").to_string());
    }
}

fn ask(env: &Env, folder: &str, scope: &[&str], told: &mut Told) -> Outcome {
    let machine = Machine::new(env, "D:/fixture").unwrap();
    let meta = json!({ "scope": scope, "targetDir": folder, "writer": "s|a" }).as_object().unwrap().clone();
    acquire(&machine, Request { ticket: ticket_name(now_ms()), label: "rust", jobs: 4, meta, park_cap_ms: START_WAIT_MS, quiet_ms: 0 }, told).unwrap()
}

fn note(log: &str, line: &str) {
    std::fs::OpenOptions::new().append(true).create(true).open(log).unwrap().write_all(format!("{line}\n").as_bytes()).unwrap();
}

#[test]
fn a_node_ticket_and_a_rust_ticket_take_turns() {
    let at = Fixture::new("turns", 4);
    let log = at.path("log");
    let first = ask(&at.env, "D:/a", &[], &mut Told::default()).slot.expect("an idle machine grants at once");
    let node = |name: &str, folder: &str| {
        let script = "const { acquireBuildSlot } = await import('./scripts/broker/build-slot.mjs');
const { appendFileSync } = await import('node:fs');
const [name, folder, log, held] = process.argv.slice(1);
const slot = acquireBuildSlot('cargo build', { jobs: 4, elastic: true, force: true, label: name, cwd: 'D:/fixture', meta: { scope: [], targetDir: folder } });
appendFileSync(log, `${name} on\\n`);
setTimeout(() => { appendFileSync(log, `${name} off\\n`); slot.release(); }, Number(held));";
        let held = HELD.as_millis().to_string();
        let mut run = Command::new("node");
        run.args(["--input-type=module", "-e", script, name, folder, &log, &held]).current_dir(kit_root()).env_clear().envs(at.env.iter());
        run.spawn().expect("node")
    };
    thread::scope(|scope| {
        let rust = |name: &'static str, folder: &'static str| {
            let (env, log) = (at.env.clone(), log.clone());
            scope.spawn(move || {
                let slot = ask(&env, folder, &[], &mut Told::default()).slot.expect("its turn");
                note(&log, &format!("{name} on"));
                thread::sleep(HELD);
                note(&log, &format!("{name} off"));
                drop(slot);
            })
        };
        let waits = |n: usize| until("the build queues", || at.tickets().len() == n);
        // The third waits for the folder of the second, the others for cores.
        let mut one = node("node-1", "D:/b");
        waits(1);
        let two = rust("rust-2", "D:/c");
        waits(2);
        let mut three = node("node-3", "D:/c");
        waits(3);
        let four = rust("rust-4", "D:/b");
        waits(4);
        drop(first);
        assert!(one.wait().unwrap().success() && three.wait().unwrap().success());
        two.join().unwrap();
        four.join().unwrap();
    });
    let ran = std::fs::read_to_string(&log).unwrap();
    let expected: Vec<String> = ["node-1", "rust-2", "node-3", "rust-4"].iter().flat_map(|name| [format!("{name} on"), format!("{name} off")]).collect();
    assert_eq!(ran.lines().collect::<Vec<_>>(), expected);
    assert!(at.holds().is_empty() && at.tickets().is_empty());
}

#[test]
fn a_wait_that_ends_leaves_no_ticket_and_says_where_it_went() {
    let at = Fixture::new("give-up", 4);
    let held = ask(&at.env, "D:/a", &[], &mut Told::default()).slot;
    let folder = ask(&at.env, "D:/a", &[], &mut Told { limit_ms: Some(1000), ..Told::default() });
    let cores = ask(&at.env, "D:/b", &[], &mut Told { limit_ms: Some(1000), ..Told::default() });
    assert!(folder.slot.is_none() && folder.waited.folder >= 1000 && folder.waited.cores == 0, "{:?}", folder.waited);
    assert!(cores.slot.is_none() && cores.waited.cores >= 1000 && cores.waited.folder == 0, "{:?}", cores.waited);
    assert!(at.tickets().is_empty());
    drop(held);
}

#[test]
fn an_edit_under_way_lands_before_the_build_starts() {
    let at = Fixture::new("edit", 4);
    let (file, crate_dir) = (at.path("game/src/lib.rs"), at.path("game"));
    let place = Place { cwd: &crate_dir, env: &at.env };
    open_window(&file, "s|b", 60, kind::REFUSED, now_ms(), place).unwrap();
    let landed = thread::scope(|scope| {
        let lands = scope.spawn(|| {
            until("the build queues", || at.tickets().len() == 1);
            thread::sleep(HELD);
            assert!(at.holds().is_empty(), "it held nothing meanwhile");
            settle_windows(&file, "s|b", 30, now_ms(), place).unwrap();
            now_ms()
        });
        let mut told = Told::default();
        let out = ask(&at.env, &at.path("target"), &[&crate_dir], &mut told);
        assert!(out.slot.expect("its turn").taken_ms >= lands.join().unwrap());
        assert_eq!((told.parked.len(), out.edits.len()), (1, 1));
        out.waited.edit
    });
    assert!(landed > 0);
    // An edit begun after a build asked holds nothing up, and the writer's own never does.
    open_window(&file, "s|a", 60, kind::REFUSED, now_ms(), place).unwrap();
    assert!(ask(&at.env, &at.path("target"), &[&crate_dir], &mut Told::default()).edits.is_empty());
}

#[test]
fn an_edit_of_the_file_a_crate_fails_in_goes_first_though_it_began_later() {
    let at = Fixture::new("fix-turn", 4);
    let file = at.write("game/src/lib.rs", "broken");
    let (crate_dir, now) = (at.path("game"), iso_string(now_ms()));
    let mark = json!({ "crate": crate_dir, "since": now, "checkedAt": now, "file": file.replace('\\', "/"), "hash": hash_of(b"broken"), "told": [] });
    at.write("slots/broken-crates/x.json", &mark.to_string());
    let place = Place { cwd: &crate_dir, env: &at.env };
    let ticket = json!({ "name": "t", "ts": iso_string(now_ms() - 1000), "scope": [crate_dir], "writer": "s|a" });
    open_window(&file, "s|b", 60, kind::REFUSED, now_ms(), place).unwrap();
    assert!(parked_on(&ticket, now_ms(), place).unwrap());
    assert!(!parked_on(&ticket, now_ms() + 91_000, place).unwrap(), "one turn, and it is over");
    at.write("game/src/lib.rs", "changed since");
    assert!(!parked_on(&ticket, now_ms(), place).unwrap(), "no longer the known break");
}

#[test]
fn a_build_that_holds_a_folder_past_five_minutes_is_told_of_once() {
    let at = Fixture::new("long", 4);
    let hold = |minutes: i64| json!({ "name": "slot-1", "ts": iso_string(now_ms() - minutes * 60_000), "writer": "s|a", "pid": 7, "label": "x: cargo test", "targetDir": "D:/a" });
    let queue = [json!({ "writer": "s|", "label": "y: cargo check", "targetDir": "D:\\A" }), json!({ "label": "elsewhere", "targetDir": "D:/b" })];
    let slots = at.path("slots");
    report_long_hold(&slots, &hold(4), &queue, now_ms());
    assert!(at.names_in("slots/long-hold-notices").is_empty());
    report_long_hold(&slots, &hold(6), &queue, now_ms());
    assert_eq!(at.names_in("slots/long-hold-notices"), ["s--slot-1.notice"]);
    let text = std::fs::read_to_string(at.path("slots/long-hold-notices/s--slot-1.notice")).unwrap();
    assert!(text.contains("for 6 min") && text.contains("holder, agent a (pid 7): x: cargo test"), "{text}");
    assert!(text.contains("  the main thread: y: cargo check") && !text.contains("elsewhere"), "{text}");
    std::fs::rename(at.path("slots/long-hold-notices/s--slot-1.notice"), at.path("slots/long-hold-notices/s--slot-1.told")).unwrap();
    report_long_hold(&slots, &hold(7), &queue, now_ms());
    assert_eq!(at.names_in("slots/long-hold-notices"), ["s--slot-1.told"]);
}

#[test]
fn an_edit_that_never_lands_is_waited_for_no_longer_than_the_cap() {
    const CAP_MS: i64 = 1500;
    let at = Fixture::new("cap", 4);
    let (file, crate_dir) = (at.path("game/src/lib.rs"), at.path("game"));
    open_window(&file, "s|b", 60, kind::REFUSED, now_ms(), Place { cwd: &crate_dir, env: &at.env }).unwrap();
    let machine = Machine::new(&at.env, "D:/fixture").unwrap();
    let meta = json!({ "scope": [crate_dir], "targetDir": "D:/a", "writer": "s|a" }).as_object().unwrap().clone();
    let out = acquire(&machine, Request { ticket: ticket_name(now_ms()), label: "rust", jobs: 4, meta, park_cap_ms: CAP_MS, quiet_ms: 0 }, &mut Told::default()).unwrap();
    let waited = out.slot.expect("it starts all the same").taken_ms - out.asked_ms;
    assert!((CAP_MS..CAP_MS * 4).contains(&waited), "{waited} ms");
}
