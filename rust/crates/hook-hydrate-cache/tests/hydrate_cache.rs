//! The cases of hooks/hydrate-cache.test.mjs, the staleness test, and the comparison with the JavaScript. A kit folder
//! that holds no script shows whether a start was tried: the check faults when it was.

use std::fs::{File, FileTimes};
use std::time::{Duration, SystemTime};

use hook_core::testing::{TempDir, TestCall};
use hook_core::{Check, Verdict};
use hook_hydrate_cache::CHECK;
use hook_parity::{check_cases, Pair, Side};
use serde_json::{json, Value};

const HOUR: Duration = Duration::from_secs(3600);

fn stop() -> Value {
    json!({ "hook_event_name": "Stop" })
}

fn aged(file: &str, age: Duration) {
    let times = FileTimes::new().set_modified(SystemTime::now() - age);
    File::options().write(true).open(file).and_then(|file| file.set_times(times)).expect("file time");
}

struct World {
    folder: TempDir,
}

impl World {
    /// A repo with one ticket an hour old, registered, and a cache built just now.
    fn new() -> World {
        let folder = TempDir::new("hydrate");
        folder.write("repo/.git/HEAD", "ref: refs/heads/main\n");
        folder.write("repo/.git/objects/info/packs", "");
        folder.write("repo/.git/refs/heads/.keep", "");
        folder.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        aged(&folder.write("repo/.ai/tickets/KIT-T001-a.md", "x\n"), HOUR);
        folder.write("kit/README.md", "no scripts\n");
        folder.write("cache.db", "");
        let repo = folder.path("repo").replace('\\', "/");
        folder.write("registry.json", &format!("{{\"projects\":{{\"a\":\"{repo}\"}}}}"));
        World { folder }
    }

    fn call(&self) -> TestCall {
        TestCall::new(stop())
            .cwd(&self.folder.path("repo"))
            .kit_root(&self.folder.path("kit"))
            .env("PATH", &std::env::var("PATH").expect("PATH"))
            .env("CLAUDE_KIT_REGISTRY", &self.folder.path("registry.json"))
            .env("CLAUDE_KIT_DB", &self.folder.path("cache.db"))
    }

    fn run(&self) -> Verdict {
        self.call().run(CHECK)
    }

    fn starts_nothing(&self) -> bool {
        self.run().is_ok_and(|answer| answer.faults.is_empty() && answer.notes.is_empty() && answer.printed.is_empty())
    }
}

#[test]
fn a_current_cache_starts_nothing() {
    assert!(World::new().starts_nothing());
}

#[test]
fn a_current_cache_of_two_hundred_tickets_starts_no_program_and_stays_in_its_time() {
    let world = World::new();
    for at in 2..200 {
        aged(&world.folder.write(&format!("repo/.ai/tickets/KIT-T{at:03}-a.md"), "x\n"), HOUR);
    }
    world.call().assert_within(CHECK, CHECK.budget()).expect("never a fault");
}

#[test]
fn a_newer_ticket_or_a_missing_cache_starts_the_script() {
    let newer = World::new();
    aged(&newer.folder.path("cache.db"), 2 * HOUR);
    assert!(newer.run().is_err());

    let missing = World::new();
    std::fs::remove_file(missing.folder.path("cache.db")).expect("cache");
    assert!(missing.run().is_err());
}

#[test]
fn an_unadopted_repo_starts_nothing() {
    let world = World::new();
    std::fs::remove_dir_all(world.folder.path("repo/.ai")).expect("store");
    std::fs::remove_file(world.folder.path("cache.db")).expect("cache");
    assert!(world.starts_nothing());
}

fn registered(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"H\"\n");
    side.write("repo/.ai/tickets/H-T001-x.md", "---\nid: H-T001\ntitle: x\nstatus: todo\n---\n");
    let repo = side.repo.replace('\\', "/");
    side.write("registry.json", &format!("{{\"projects\":{{\"hydeproj\":\"{repo}\"}}}}\n"));
}

/// The receipt up to the cache's path, which names each fixture.
fn counted(text: &str) -> &str {
    text.split(" -> ").next().unwrap_or("")
}

#[test]
fn a_refresh_and_then_a_current_cache_read_as_the_javascript() {
    // The cache is a binary file, so it is not compared as text: what is said is.
    let pair = Pair::new(registered);
    let payload = |side: &Side| json!({ "hook_event_name": "Stop", "session_id": "parity", "cwd": side.repo });
    let first = pair.compare(CHECK, payload);
    assert_eq!(first.javascript.status, first.rust.status);
    assert_eq!(counted(&first.javascript.stderr), counted(&first.rust.stderr), "{first:#?}");
    let second = pair.compare(CHECK, payload);
    assert!(second.javascript.stderr.is_empty() && second.rust.stderr.is_empty(), "{second:#?}");
}

#[test]
fn an_unadopted_repo_and_a_broken_registry_answer_as_the_javascript_does() {
    check_cases(CHECK, |side| std::fs::remove_dir_all(format!("{}/.ai", side.repo)).expect("unadopted"), &[stop()]);
    let broken = |side: &Side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"H\"\n");
        side.write("registry.json", "garbage{{{not json");
    };
    let pair = Pair::new(broken);
    let report = pair.compare(CHECK, |side| json!({ "hook_event_name": "Stop", "session_id": "parity", "cwd": side.repo }));
    assert_eq!((report.javascript.status, report.rust.status), (0, 0), "{report:#?}");
}
