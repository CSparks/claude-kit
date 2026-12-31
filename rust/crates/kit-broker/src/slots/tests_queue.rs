//! The queue rules and the write half of the slot store, against the JavaScript they are read beside: both take turns through
//! the same tickets and holds.

use serde_json::{json, Value};

use super::build_grant::{Ask, Room, LONG_HOLD_MS};
use super::build_slot_store::{live_holds, read_rec};
use super::build_width::{target_dir_of, target_is_cold, width_for, Width};
use super::cargo_targets::Targets;
use super::iso_time::iso_string;
use super::queue_order::{live_tickets, may_start, order_tickets, text};
use super::slot_write::{discard, rewrite_record, ticket_name, write_record};
use super::tests_support::{node, strings};
use super::wait_reason::wait_reason;
use super::write_window::{blocking_windows, kind, open_window, settle_windows, Place};
use crate::lock::hostname;
use crate::scratch::Scratch;
use kit_base::Env;

const NOW: i64 = 1_800_000_000_000;

fn named(minutes_ago: i64, tail: &str) -> String {
    format!("{:015}-1-{tail}", NOW - minutes_ago * 60_000)
}

#[test]
fn tickets_are_ordered_as_the_javascript_orders_them() {
    let ticket = |minutes: i64, tail: &str, more: Value| {
        let mut ticket = json!({ "name": named(minutes, tail) });
        ticket.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        ticket
    };
    let line = vec![
        ticket(1, "check", json!({ "kind": "check", "targetDir": "D:/a/target" })),
        ticket(9, "test", json!({ "kind": "test", "targetDir": "D:\\A\\target\\" })),
        ticket(8, "elsewhere", json!({ "kind": "test", "targetDir": "D:/b/target" })),
        ticket(16, "old-test", json!({ "kind": "test", "targetDir": "D:/a/target" })),
        ticket(7, "g1", json!({ "group": "g" })),
        ticket(2, "g2", json!({ "group": "g", "priority": true })),
        ticket(3, "g-late", json!({ "group": "g", "priority": false })),
    ];
    let script = "const { orderTickets } = await import('./scripts/broker/slot-order.mjs'); console.log(JSON.stringify(orderTickets(input.line, input.now)));";
    let ours: Vec<String> = order_tickets(line.clone(), NOW).iter().map(|t| text(t, "name").to_string()).collect();
    assert_eq!(json!(ours), node(script, &json!({ "line": line, "now": NOW })));
}

#[test]
fn the_first_build_that_fits_starts_until_one_ahead_has_waited_too_long() {
    let (young, old, me) = (named(1, "a"), named(4, "a"), named(0, "me"));
    assert!(may_start(&me, &[(&young, false), (&me, true)], NOW));
    assert!(!may_start(&me, &[(&old, false), (&me, true)], NOW), "passed long enough");
    assert!(!may_start(&me, &[(&young, true), (&me, true)], NOW));
    assert!(!may_start(&me, &[(&me, false)], NOW));
}

#[test]
fn grants_and_wait_reasons_equal_the_javascript() {
    let held = |jobs: i64, ago_ms: i64| json!({ "jobs": jobs, "ts": iso_string(NOW - ago_ms), "pid": 7, "label": "other", "targetDir": "D:/o" });
    let gib = (1u64 << 30) as f64;
    let mut cases = Vec::new();
    for holds in [vec![], vec![held(8, 1000)], vec![held(12, 90_000)], vec![held(14, LONG_HOLD_MS)], vec![held(4, 1000), held(6, 90_000)]] {
        for (jobs, elastic) in [(24, true), (3, true), (6, false), (14, false)] {
            for free in [1e15, 40.0 * gib, 3.0 * gib] {
                cases.push(json!({ "holds": holds, "jobs": jobs, "elastic": elastic, "free": free }));
            }
        }
    }
    let ours: Vec<Value> = cases
        .iter()
        .map(|case| {
            let holds = case["holds"].as_array().unwrap();
            let room = Room { budget: 14, holds, commit_free: case["free"].as_f64().unwrap(), now_ms: NOW };
            let ticket = json!({ "name": "t", "jobs": case["jobs"], "elastic": case["elastic"], "targetDir": "D:/x" });
            json!([room.grant(Ask::of(&ticket, 14)), wait_reason(&ticket, &[], false, room, Width::Scope)])
        })
        .collect();
    let script = "Date.now = () => input.now;
const { grantFor } = await import('./scripts/broker/build-grant.mjs');
const { waitReason } = await import('./scripts/broker/build-wait-reason.mjs');
console.log(JSON.stringify(input.cases.map((c) => [
  grantFor({ requested: c.jobs, elastic: c.elastic, budget: 14, held: c.holds, commitFreeBytes: c.free, now: input.now }),
  waitReason({ name: 't', jobs: c.jobs, elastic: c.elastic, targetDir: 'D:/x' }, { holds: c.holds, budget: 14, commitFreeBytes: c.free }),
])));";
    assert_eq!(json!(ours), node(script, &json!({ "cases": cases, "now": NOW })));
}

#[test]
fn a_folder_of_few_crates_asks_for_few_cores() {
    let dir = Scratch::new("width");
    assert!(target_is_cold("") && target_is_cold(&dir.root()));
    dir.write("debug/deps/x", "");
    assert!(!target_is_cold(&dir.root()));
    let ask = |crates, cold, width| width_for(24, crates, cold, width);
    assert_eq!([ask(1, false, Width::Scope), ask(5, false, Width::Scope), ask(8, false, Width::Scope), ask(9, false, Width::Scope)], [4, 5, 6, 24]);
    assert_eq!([ask(1, true, Width::Scope), ask(1, false, Width::Full), ask(0, false, Width::Scope)], [24; 3]);
}

#[test]
fn the_target_folder_and_the_targets_come_from_the_command_line() {
    let root = if cfg!(windows) { "D:\\" } else { "/" };
    let env = Env::from_pairs([("CARGO_TARGET_DIR", "lane")]);
    let dir = |args: &[&str], env: &Env| target_dir_of(&strings(args), env, "meta", &format!("{root}w")).replace('\\', "/");
    let slashed = root.replace('\\', "/");
    assert_eq!(dir(&["test", "--target-dir", "a", "--", "--target-dir=b"], &env), format!("{slashed}w/a"));
    assert_eq!(dir(&["test", "--", "--target-dir=b"], &env), format!("{slashed}w/lane"));
    assert_eq!(dir(&["test"], &Env::default()), "meta");
    let lines = [vec!["test", "--lib"], vec!["test"], vec!["test", "--tests"], vec!["test", "--test=a", "--example", "b", "--", "--bin", "c"], vec!["build", "--bin"], vec!["build", "--bin", "x", "--bench", "y"]];
    let ours: Vec<Value> = lines.iter().map(|line| Targets::selected_by(&strings(line)).map_or(Value::Null, |t| t.to_value())).collect();
    let script = "const { targetSelection } = await import('./scripts/broker/cargo-targets.mjs'); console.log(JSON.stringify(input.map(targetSelection)));";
    assert_eq!(json!(ours), node(script, &json!(lines)));
}

#[test]
fn records_are_written_whole_and_a_deleted_one_stays_deleted() {
    let dir = Scratch::new("slot-write");
    let (root, path) = (dir.root(), dir.path("slot-1"));
    let live = json!({ "pid": std::process::id(), "host": hostname(), "jobs": 2 });
    assert!(!rewrite_record(&root, &path, &live), "there was none");
    write_record(&root, &path, &live).unwrap();
    assert!(rewrite_record(&root, &path, &json!({ "pid": std::process::id(), "host": hostname(), "jobs": 9 })));
    assert_eq!(live_holds(&root, NOW).unwrap()[0]["jobs"], 9);
    let names = |dir: &str| std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect::<Vec<_>>();
    assert_eq!((names(&root), names(&dir.path("writing"))), (vec!["slot-1".to_string(), "writing".to_string()], vec![]), "nothing half written is left, nor was it in the slot folder itself");
    assert!(discard(&path) && discard(&path));
}

/// A record last written long ago that nobody may read for a moment, as while a scanner has it open.
#[cfg(windows)]
#[test]
fn a_live_record_that_cannot_be_read_for_a_moment_is_neither_deleted_nor_free() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_DELETE: u32 = 4;
    let dir = Scratch::new("locked");
    let live = json!({ "pid": std::process::id(), "host": hostname(), "jobs": 2 }).to_string();
    let (hold, ticket) = (dir.write("slot-1", &live), dir.write(&format!("queue/{}", named(1, "a")), &live));
    let later = kit_base::Clock::system().now_ms + 60_000;
    let locked = [&hold, &ticket].map(|path| std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_DELETE).open(path).unwrap());
    let holds = live_holds(&dir.root(), later).unwrap();
    assert_eq!(holds, [json!({ "name": "slot-1", "unreadable": true })], "the folder stays taken");
    assert!(live_tickets(&dir.path("queue"), later).unwrap().is_empty());
    let script = "const { liveHolds, liveTicketRecords } = await import('./scripts/broker/build-slot-store.mjs');
Date.now = () => input.later;
console.log(JSON.stringify([liveHolds(input.dir), liveTicketRecords(input.dir + '/queue')]));";
    assert_eq!(node(script, &json!({ "dir": dir.root(), "later": later })), json!([holds, []]));
    drop(locked);
    assert_eq!((live_holds(&dir.root(), later).unwrap().len(), live_tickets(&dir.path("queue"), later).unwrap().len()), (1, 1));
}

#[test]
fn live_tickets_drop_the_dead_and_leave_a_half_written_one() {
    let dir = Scratch::new("tickets");
    let live = json!({ "pid": std::process::id(), "host": hostname(), "jobs": 2 });
    dir.write(&named(1, "b"), &live.to_string());
    dir.write(&named(2, "a"), &live.to_string());
    let dead = dir.write(&named(3, "dead"), &json!({ "pid": 4_000_000_001u32, "host": hostname() }).to_string());
    let half = dir.write(&named(3, "half"), "{");
    let now = kit_base::Clock::system().now_ms;
    let names: Vec<String> = live_tickets(&dir.root(), now).unwrap().iter().map(|t| text(t, "name").to_string()).collect();
    assert_eq!(names, [named(2, "a"), named(1, "b")]);
    assert!(read_rec(&dead).is_none() && !std::path::Path::new(&dead).exists() && std::path::Path::new(&half).exists());
    let (one, two) = (ticket_name(NOW), ticket_name(NOW));
    assert!(one != two && one.starts_with(&format!("00{NOW}-")), "{one}");
}

#[test]
fn a_build_waits_for_edits_of_others_begun_before_it_asked() {
    let dir = Scratch::new("blocking");
    let env = Env::from_pairs([("CLAUDE_KIT_BUILD_SLOT_DIR", dir.root().as_str())]);
    let at = Place { cwd: &dir.root(), env: &env };
    let file = dir.path("game/src/lib.rs");
    let game = dir.path("game");
    open_window(&file, "s|a", 60, kind::REFUSED, NOW, at).unwrap();
    let seen = |writer: &str, asked: i64| blocking_windows(&[&game], writer, asked, NOW + 10, at).unwrap().len();
    assert_eq!([seen("s|b", NOW), seen("s|b", NOW - 1), seen("s|a", NOW)], [1, 0, 0]);
    settle_windows(&file, "s|a", 30, NOW + 5, at).unwrap();
    assert_eq!(seen("s|b", NOW + 5), 0, "it landed");
}
