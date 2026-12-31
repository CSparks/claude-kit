//! Builds that ask at the same moment: one of them gets a folder, all together stay within the budget, and those that can
//! share a compile do.
#![cfg(windows)]

mod support;

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::Barrier;
use std::thread;
use std::time::Duration;

use kit_broker::slots::build_slot_store::live_holds;
use kit_broker::slots::slot_write::ticket_name;
use kit_build::machine::{now_ms, Machine, Seen};
use kit_build::queue::{acquire, Request, Waiting};
use kit_build::slot::Slot;
use serde_json::{json, Value};
use support::{kit_root, Fixture, GAME_LIB};

const BUDGET: u32 = 8;
const ASKING: usize = 8;
const SAME_MOMENT_MS: i64 = 25;

/// A build that leaves when it is told to wait once more than this.
struct Waits(u32);

impl Waiting for Waits {
    fn gives_up(&mut self, _: &Seen, _: i64) -> bool {
        let is_over = self.0 == 0;
        self.0 = self.0.saturating_sub(1);
        is_over
    }

    fn parked(&mut self, _: &Value) {}
}

fn ask(at: &Fixture, folder: &str, jobs: i64) -> Option<Slot> {
    ask_waiting(at, folder, jobs, 0)
}

fn ask_waiting(at: &Fixture, folder: &str, jobs: i64, waits: u32) -> Option<Slot> {
    ask_as(at, ticket_name(now_ms()), folder, jobs, waits)
}

fn ask_as(at: &Fixture, ticket: String, folder: &str, jobs: i64, waits: u32) -> Option<Slot> {
    let machine = Machine::new(&at.env, "D:/fixture").unwrap();
    let meta = json!({ "scope": [], "targetDir": folder, "writer": "s|a" }).as_object().unwrap().clone();
    acquire(&machine, Request { ticket, label: "rust", jobs, meta, park_cap_ms: 0, quiet_ms: 0 }, &mut Waits(waits)).unwrap().slot
}

/// The holds that stand once every one of `folders` was asked for at the same moment and has its answer.
fn asked_together(at: &Fixture, folders: &[&str], jobs: i64, waits: u32) -> Vec<Value> {
    let (start, answered) = (Barrier::new(folders.len()), Barrier::new(folders.len() + 1));
    thread::scope(|scope| {
        for folder in folders {
            let (start, answered) = (&start, &answered);
            scope.spawn(move || {
                start.wait();
                let slot = ask_waiting(at, folder, jobs, waits);
                answered.wait();
                answered.wait();
                drop(slot);
            });
        }
        answered.wait();
        let holds = live_holds(&at.path("slots"), now_ms()).unwrap();
        answered.wait();
        holds
    })
}

#[test]
fn eight_builds_that_ask_at_the_same_moment_are_never_granted_twice_in_one_folder() {
    let at = Fixture::new("grant-folder", BUDGET);
    let mut granted = 0;
    for turn in 0..150 {
        let holds = asked_together(&at, &["D:/a"; ASKING], 1, 0);
        assert!(holds.len() <= 1, "try {turn}: {} builds hold the folder", holds.len());
        granted += holds.len();
    }
    assert!(granted > 100, "only {granted} tries granted a build");
}

#[test]
fn builds_of_two_folders_asked_at_the_same_moment_stay_within_the_core_budget() {
    let at = Fixture::new("grant-cores", BUDGET);
    let mut both = 0;
    // Two of the last kind fit together, once the later one has let the earlier one go first.
    for (turn, (jobs, waits)) in (0..150).zip([(8, 0), (5, 0), (8, 0), (5, 0), (4, 1)].into_iter().cycle()) {
        let holds = asked_together(&at, &["D:/a", "D:/b"], jobs, waits);
        let cores: i64 = holds.iter().map(|hold| hold["jobs"].as_i64().unwrap()).sum();
        assert!(cores <= i64::from(BUDGET), "try {turn}: {cores} of {BUDGET} cores are held");
        both += usize::from(holds.len() == 2);
    }
    assert!(both > 10, "two builds that fit ran together {both} times");
}

#[test]
fn a_process_that_dies_while_it_takes_the_grant_holds_nobody_up() {
    let at = Fixture::new("grant-dies", BUDGET);
    let script = "const { grantTurn } = await import('./scripts/broker/build-slot-store.mjs');
console.log(grantTurn().take());
setInterval(() => {}, 1000);";
    let mut run = Command::new("node");
    run.args(["--input-type=module", "-e", script]).current_dir(kit_root()).env_clear().envs(at.env.iter()).stdout(Stdio::piped());
    let mut child = run.spawn().unwrap();
    let mut said = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut said).unwrap();
    assert_eq!(said.trim(), "true");
    assert!(ask(&at, "D:/a", 1).is_none(), "one process at a time decides on a grant");
    child.kill().unwrap();
    child.wait().unwrap();
    // A turn that outlived its process would leave this build without one, as above.
    assert!(ask(&at, "D:/a", 1).is_some());
}

/// A file that cannot be written answers "access denied", as one does while a scanner looks at it.
fn deny(lock: &str, is_denied: bool) {
    let mut access = std::fs::metadata(lock).unwrap().permissions();
    access.set_readonly(is_denied);
    std::fs::set_permissions(lock, access).unwrap();
}

#[test]
fn a_lock_file_that_answers_access_denied_makes_a_build_wait_and_no_more() {
    let at = Fixture::new("grant-denied", BUDGET);
    assert!(ask(&at, "D:/a", 1).is_some());
    let lock = at.path("slots/grant.lock");
    deny(&lock, true);
    let script = "const { grantTurn } = await import('./scripts/broker/build-slot-store.mjs');
console.log(grantTurn().take(0));";
    let node = Command::new("node").args(["--input-type=module", "-e", script]).current_dir(kit_root()).env_clear().envs(at.env.iter()).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&node.stdout).trim(), "false", "{}", String::from_utf8_lossy(&node.stderr));
    thread::scope(|scope| {
        let build = scope.spawn(|| ask(&at, "D:/a", 1).is_some());
        thread::sleep(Duration::from_millis(300));
        assert!(!build.is_finished(), "it waits for its turn");
        deny(&lock, false);
        assert!(build.join().unwrap());
    });
}

#[test]
fn two_builds_that_ask_at_the_same_moment_share_a_round() {
    let at = Fixture::new("grant-round", BUDGET);
    let game = at.game();
    let asked_ms = |line: &Value| line["id"].as_str().unwrap().split('-').next().unwrap().parse::<i64>().unwrap();
    let mut together = 0;
    for turn in 0..16 {
        at.write("game/src/lib.rs", &format!("// {turn}\n{GAME_LIB}"));
        let runs = ["s|a", "s|b"].map(|writer| {
            let mut run = at.rust(&game, &["test", "--lib"]);
            run.env("CLAUDE_KIT_BUILD_WRITER", writer).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()
        });
        for mut run in runs {
            assert!(run.wait().unwrap().success());
        }
        let ends: Vec<Value> = at.log().into_iter().filter(|line| line["event"] == "end").skip(turn * 2).collect();
        assert_eq!(ends.len(), 2, "try {turn}");
        // The system may start one of the two programs much later than the other.
        let apart = (asked_ms(&ends[0]) - asked_ms(&ends[1])).abs();
        if apart > SAME_MOMENT_MS {
            continue;
        }
        together += 1;
        assert!(ends.iter().any(|line| line["round"]["leads"] == true && line["round"]["members"] == 2), "try {turn}, {apart} ms apart: {ends:?}");
        let compiled: usize = ends.iter().map(|line| line["crates_recompiled"].as_array().unwrap().len()).sum();
        assert_eq!(compiled, 1, "try {turn}: {ends:?}");
    }
    assert!(together > 3, "the two asked at the same moment {together} times");
}

#[test]
fn a_node_and_a_rust_build_that_ask_at_the_same_moment_take_turns() {
    const TRIES: i64 = 50;
    const EVERY_MS: i64 = 700;
    const HELD_MS: i64 = 400;
    /// How long the Node build needs from each of its two looks at the holds to what it does next.
    const NODE_GAP_MS: i64 = 100;
    /// The Rust build asks this much before it at the first try and `LATER_MS` later at each one after, to well past its first
    /// look. A look takes from 20 ms to several times that under load, so no one moment meets the Node build's looks; this
    /// span does, and holds tries that either side wins.
    const BEFORE_MS: i64 = 200;
    const LATER_MS: i64 = 7;
    /// It has the earlier ticket all the same, so neither stands behind the other.
    const NAMED_EARLIER_MS: i64 = 200;
    let at = Fixture::new("grant-node", BUDGET);
    let begin = now_ms() + 3000;
    let script = "const { acquireBuildSlot } = await import('./scripts/broker/build-slot.mjs');
const [begin, tries, every, held, gap] = process.argv.slice(1).map(Number);
const until = (at) => { while (Date.now() < at); };
const probes = { gameRunning: () => false, commitFreeBytes: () => { until(Date.now() + gap); return Infinity; } };
const spans = [];
for (let n = 0; n < tries; n++) {
  until(begin + n * every);
  const slot = acquireBuildSlot('cargo build', { jobs: 1, elastic: true, force: true, label: 'node', cwd: 'D:/fixture', probes, shouldCancel: () => true, meta: { scope: [], targetDir: 'D:/a' } });
  const from = Date.now();
  until(begin + n * every + held);
  if (!slot.cancelled) spans.push([from, Date.now()]);
  slot.release();
}
console.log(JSON.stringify(spans));";
    let mut run = Command::new("node");
    run.args(["--input-type=module", "-e", script]).args([begin, TRIES, EVERY_MS, HELD_MS, NODE_GAP_MS].map(|n| n.to_string()));
    let node = run.current_dir(kit_root()).env_clear().envs(at.env.iter()).stdout(Stdio::piped()).spawn().unwrap();
    let until = |at: i64| {
        while now_ms() < at {
            std::hint::spin_loop();
        }
    };
    // From when to when each held the folder.
    let rust: Vec<(i64, i64)> = (0..TRIES)
        .filter_map(|n| {
            until(begin + n * EVERY_MS - BEFORE_MS + n * LATER_MS);
            let slot = ask_as(&at, ticket_name(now_ms() - NAMED_EARLIER_MS), "D:/a", 1, 0);
            let from = now_ms();
            until(begin + n * EVERY_MS + HELD_MS);
            slot.map(|_held| (from, now_ms()))
        })
        .collect();
    let node: Vec<(i64, i64)> = serde_json::from_slice(&node.wait_with_output().unwrap().stdout).unwrap();
    let both: Vec<_> = rust.iter().flat_map(|one| node.iter().map(move |other| (one, other))).filter(|(one, other)| one.0 < other.1 && other.0 < one.1).collect();
    assert!(both.is_empty(), "both held the folder {} times in {TRIES} tries", both.len());
    assert!((rust.len() + node.len()) as i64 > TRIES / 2 && !rust.is_empty() && !node.is_empty(), "Rust {}, Node {}", rust.len(), node.len());
}
