//! Which copies a publish deletes, and that it never deletes one in use, nor anything through a link.

mod place;

use std::fs;

use kit_base::published_link::make;
use kit_broker::lock::hostname;
use place::{age, names, waiting_program, Place, Running};
use serde_json::json;

const DEAD_PID: u32 = 2_147_483_646;
const VERY_OLD_DAYS: u32 = 400;

fn holds(place: &Place, sha: &str) -> bool {
    fs::exists(place.dir.path(&format!("runtime/{sha}/scripts/lib.txt"))).unwrap()
}

/// Publishes one more commit with `--keep 1` and says what was reported.
fn prune(place: &Place) -> String {
    place.commit();
    let answer = place.publish(&["--keep", "1"]);
    assert_eq!(answer.code, 0, "{}", answer.stderr);
    answer.stderr
}

#[test]
fn the_newest_the_young_and_the_one_left_stay_and_an_old_one_goes() {
    let place = Place::new("prune-age");
    let old = place.old_copies(5);
    place.commit();
    assert_eq!(place.publish(&[]).stderr, "");
    let stays: Vec<bool> = old.iter().map(|sha| holds(&place, sha)).collect();
    assert_eq!(stays, [false, false, false, true, true], "the new copy and two more are the three newest");
    age(&place.copy(&old[3]), 1);
    assert_eq!(prune(&place), "");
    assert!(holds(&place, &old[3]) && !holds(&place, &old[4]), "a day is young");
    assert!(!names(&place.runtime()).iter().any(|name| name.starts_with('.')));
}

#[test]
fn a_copy_something_runs_from_stays() {
    let mut place = Place::new("prune-held");
    let old = place.old_copies(7);
    let [marked, dead_mark, named, run, broker, dead_broker, left] = &old[..] else { panic!("{old:?}") };
    place.dir.write(&format!("runtime/{marked}/.in-use/{}", std::process::id()), "");
    place.dir.write(&format!("runtime/{dead_mark}/.in-use/{DEAD_PID}"), "");
    let by_line = Running::start(std::env::current_exe().unwrap(), &["waits_for_its_input", "--ignored", &place.dir.path(&format!("runtime/{named}/scripts/lib.txt")).replace('\\', "/")]);
    // Started through a link, so no command line names the copy.
    let program = format!("bin/waits{}", std::env::consts::EXE_SUFFIX);
    fs::create_dir_all(place.dir.path(&format!("runtime/{run}/bin"))).unwrap();
    fs::copy(waiting_program(), place.dir.path(&format!("runtime/{run}/{program}"))).unwrap();
    make(&place.dir.path("elsewhere"), &place.copy(run)).unwrap();
    let by_link = Running::start(place.dir.path(&format!("elsewhere/{program}")), &[]);
    let mut projects = json!({});
    for (name, pid, sha) in [("live", std::process::id(), broker), ("dead", DEAD_PID, dead_broker)] {
        fs::create_dir_all(place.dir.path(&format!("{name}/.ai"))).unwrap();
        place.dir.write(&format!("{name}/target/broker/broker.lock"), &json!({ "pid": pid, "host": hostname(), "runtime": sha }).to_string());
        projects[name] = place.dir.path(name).into();
    }
    place.dir.write("registry.json", &json!({ "projects": projects }).to_string());
    for (sha, days) in [(marked, 30), (dead_mark, 30), (run, 30)] {
        age(&place.copy(sha), days);
    }
    assert_eq!(prune(&place), "");
    let stay: Vec<bool> = old.iter().map(|sha| holds(&place, sha)).collect();
    assert_eq!(stay, [true, false, true, true, true, false, true], "`current` led to {left} until this publish ended");
    assert_eq!(prune(&place), "");
    assert!(!holds(&place, left), "the copy that was left goes with --keep 1");
    drop((by_line, by_link));
    place.env.set("CLAUDE_KIT_REGISTRY", &place.dir.path("none.json"));
    fs::remove_dir_all(place.dir.path(&format!("runtime/{marked}/.in-use"))).unwrap();
    age(&place.copy(marked), 30);
    assert_eq!(prune(&place), "");
    assert!([marked, named, run, broker].iter().all(|sha| !holds(&place, sha)), "with nothing running they go");
}

/// The program [`a_copy_something_runs_from_stays`] starts, not a test.
#[test]
#[ignore = "a program another test starts"]
fn waits_for_its_input() {
    let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
}

#[test]
fn a_broker_that_names_no_copy_holds_the_one_current_when_it_started() {
    let place = Place::new("prune-broker");
    let old = place.old_copies(3);
    fs::create_dir_all(place.dir.path("proj/.ai")).unwrap();
    let started = kit_base::Clock::system().now_ms;
    let lock = json!({ "pid": std::process::id(), "host": hostname(), "ts": kit_base::iso_time::iso_string(started) });
    place.dir.write("proj/target/broker/broker.lock", &lock.to_string());
    place.dir.write("registry.json", &json!({ "projects": { "proj": place.dir.path("proj") } }).to_string());
    for _ in ["while `current` leads there", "after"] {
        assert_eq!(prune(&place), "");
        assert_eq!(old.iter().map(|sha| holds(&place, sha)).collect::<Vec<_>>(), [false, false, true]);
    }
}

#[test]
fn doubt_about_who_runs_from_a_copy_keeps_them_all() {
    let place = Place::new("prune-doubt");
    let old = place.old_copies(3);
    place.dir.write("registry.json", "{ cut off");
    let said = prune(&place);
    assert!(said.starts_with("runtime-publish: no old copy is deleted: ") && said.contains("registry.json"), "{said}");
    assert!(old.iter().all(|sha| holds(&place, sha)));
}

#[test]
fn nothing_is_deleted_through_a_link_and_what_is_no_copy_is_left_alone() {
    let place = Place::new("prune-links");
    let [old] = &place.old_copies(1)[..] else { panic!() };
    place.published();
    for folder in ["far/unit", "modules/dep", "runtime/.staging-abc1234-7", "runtime/writer-notes"] {
        place.dir.write(&format!("{folder}/kept"), "x");
        age(&place.dir.path(folder), VERY_OLD_DAYS);
    }
    // A link named like a copy, and links inside a copy that goes.
    make(&place.dir.path("runtime/feed123"), &place.dir.path("far")).unwrap();
    make(&place.dir.path(&format!("runtime/{old}/node_modules")), &place.dir.path("modules")).unwrap();
    place.dir.write("runtime/cache/shared", "x");
    age(&place.copy(old), VERY_OLD_DAYS);
    // What a publish that died while it deleted a copy leaves.
    place.dir.write("runtime/.leaving-abc1234-7/scripts/lib.txt", "x");
    make(&place.dir.path("runtime/.leaving-abc1234-8"), &place.dir.path("far")).unwrap();
    let said = prune(&place);
    assert!(said.contains(".leaving-abc1234-8 is left for the next publish") && said.lines().count() == 1, "{said}");
    assert!(!fs::exists(place.copy(old)).unwrap() && !fs::exists(place.dir.path("runtime/.leaving-abc1234-7")).unwrap());
    for file in ["far/unit/kept", "modules/dep/kept", "runtime/feed123/unit/kept", "runtime/cache/shared", "runtime/.staging-abc1234-7/kept", "runtime/writer-notes/kept"] {
        assert!(fs::exists(place.dir.path(file)).unwrap(), "{file}");
    }
}

#[cfg(windows)]
#[test]
fn a_copy_with_an_open_file_stays_whole() {
    let place = Place::new("prune-open");
    let [old] = &place.old_copies(1)[..] else { panic!() };
    place.published();
    let before = names(&place.copy(old));
    let open = fs::File::open(place.dir.path(&format!("runtime/{old}/turns/0.txt"))).unwrap();
    let said = prune(&place);
    assert!(said.contains(&format!("{old} is kept: a file of it is in use")), "{said}");
    assert_eq!(names(&place.copy(old)), before);
    drop(open);
    assert_eq!(prune(&place), "");
    assert!(!fs::exists(place.copy(old)).unwrap());
}
