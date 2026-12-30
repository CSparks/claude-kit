//! A publish whose run is asked to end, at each of its stages, and a way back to a copy marked as faulty: `current` stays.

mod place;

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use kit_broker::builds::run_end::{ask_to_end, asked_by, note_path, NOTE_ENV};
use place::{names, Place, BACK};
use serde_json::json;

const WHO: &str = "s1|a1";
const LOOK_EVERY: Duration = Duration::from_millis(1);
const LONGEST_LOOK: Duration = Duration::from_secs(120);

/// Makes the publishes of `place` the command of a run that goes on, and gives the path of its record.
fn in_a_run(place: &mut Place) -> String {
    place.dir.write("run.json", r#"{"status":"running"}"#);
    let record = place.dir.path("run.json");
    place.env.set(NOTE_ENV, &note_path(&record));
    record
}

/// What a refused publish says and leaves: `current` on `leads`, the way back as it was, no lock and no half a copy.
fn assert_not_live(place: &Place, leads: &str, previous: &str, stage: &str) {
    let answer = place.publish(&["--keep", "1"]);
    let said = format!("runtime-publish: not published, `current` is unchanged: the run was asked to end by {WHO}\nNOT LIVE: `current` leads to {leads}\n");
    assert_eq!((answer.code, answer.stdout.as_str(), answer.stderr.as_str()), (1, "", said.as_str()), "{stage}");
    assert_eq!((place.current(), place.previous()), (leads.to_string(), previous.to_string()), "{stage}");
    assert!(!names(&place.runtime()).iter().any(|name| name.starts_with(".staging-") || name == "publish.lock"), "{stage}");
}

#[test]
fn a_run_asked_to_end_before_or_during_the_build_goes_no_further() {
    let mut place = Place::new("unwanted-build");
    let old = place.old_copies(2);
    let leads = place.published();
    let record = in_a_run(&mut place);
    place.commit();
    assert!(ask_to_end(&record, WHO).unwrap());
    assert_not_live(&place, &leads, &format!("{}\n", old[1]), "before it began");
    fs::remove_file(note_path(&record)).unwrap();

    // The program's build script asks the run to end.
    place.write("rust/Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\"tiny\"]\n");
    place.write("rust/tiny/Cargo.toml", "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    place.write("rust/tiny/src/main.rs", "fn main() {}\n");
    place.write("rust/tiny/build.rs", &format!("fn main() {{ std::fs::write({:?}, {WHO:?}).unwrap(); }}\n", note_path(&record)));
    place.write("rust/published-programs.json", &json!({ "tiny": ["tiny"] }).to_string());
    let sha = place.commit();
    assert_not_live(&place, &leads, &format!("{}\n", old[1]), "during the build");
    assert!(fs::exists(place.copy(&sha)).unwrap() && old.iter().all(|sha| fs::exists(place.copy(sha)).unwrap()), "nothing is deleted for a publish nobody wants");
}

#[test]
fn a_run_asked_to_end_while_old_copies_go_leaves_current() {
    const MANY: u32 = 8;
    let mut place = Place::new("unwanted-prune");
    let old = place.old_copies(MANY);
    let record = in_a_run(&mut place);
    place.commit();
    let copies: Vec<String> = old.iter().map(|sha| place.copy(sha)).collect();
    thread::scope(|scope| {
        scope.spawn(|| {
            let began = Instant::now();
            while copies.iter().all(|copy| Path::new(copy).exists()) && began.elapsed() < LONGEST_LOOK {
                thread::sleep(LOOK_EVERY);
            }
            assert!(ask_to_end(&record, WHO).unwrap());
        });
        assert_not_live(&place, &old[old.len() - 1], &format!("{}\n", old[old.len() - 2]), "while old copies go");
    });
}

#[test]
fn once_current_is_being_moved_the_run_is_not_ended_until_the_publish_is_through() {
    let mut place = Place::new("wanted");
    let first = place.published();
    let record = in_a_run(&mut place);
    let second = place.commit();
    let answer = place.publish(&[]);
    assert!(answer.code == 0 && answer.stdout.ends_with(&format!("\nLIVE: `current` leads to {second}\n")), "{answer:?}");
    assert!(!fs::exists(note_path(&record)).unwrap() && ask_to_end(&record, WHO).unwrap());
    assert_eq!(asked_by(&record).as_deref(), Some(WHO));
    let back = place.back();
    assert_eq!(back.stderr, format!("runtime-publish: not published, `current` is unchanged: the run was asked to end by {WHO}\nNOT LIVE: `current` leads to {second}\n"));
    fs::remove_file(note_path(&record)).unwrap();
    place.dir.write("run.json", r#"{"status":"timeout"}"#);
    let back = place.back();
    assert_eq!(back.stderr, format!("runtime-publish: not published, `current` is unchanged: the run it belongs to has ended\nNOT LIVE: `current` leads to {second}\n"));
    assert_eq!((place.current(), place.previous()), (second, format!("{first}\n")));
}

#[test]
fn nobody_goes_back_to_a_copy_marked_as_faulty() {
    let place = Place::new("faulty");
    let bad = place.published();
    let good = place.published();
    let refused = |list: &str, why: &str| {
        place.write("rust/faulty-copies.json", list);
        let answer = place.back();
        assert!(answer.code == 1 && answer.stderr.contains(why) && answer.stderr.ends_with(&format!("\nNOT LIVE: `current` leads to {good}\n")), "{answer:?}");
        assert_eq!((place.current(), place.previous()), (good.clone(), format!("{bad}\n")));
    };
    refused(&json!({ &bad: "it lost files" }).to_string(), &format!("{bad}, the copy `current` left, is marked as faulty: it lost files; "));
    refused(&json!({ format!("{bad}0"): "named longer" }).to_string(), "named longer");
    refused("{ cut off", "faulty-copies.json cannot be read");
    place.write("rust/faulty-copies.json", &json!({ &good: "another copy" }).to_string());
    assert_eq!((place.back().code, place.current()), (0, bad));
}

#[test]
fn a_step_back_without_a_checkout_goes_by_the_lists_of_the_published_copies() {
    let place = Place::new("faulty-no-checkout");
    let bad = place.published();
    let good = place.published();
    let back = || place.run(Some(BACK), &["--back"]);
    let used = "runtime-publish: no checkout is named; the list of faulty copies used: ";
    for holder in ["current", &bad] {
        let list = format!("runtime/{holder}/rust/faulty-copies.json");
        place.dir.write(&list, &json!({ &bad: "it lost files" }).to_string());
        let answer = back();
        let first = answer.stderr.lines().next().unwrap_or_default();
        assert!(answer.code == 1 && first.starts_with(used) && first.contains(holder) && first.ends_with("faulty-copies.json"), "{answer:?}");
        assert!(answer.stderr.contains(&format!("{bad}, the copy `current` left, is marked as faulty: it lost files; ")), "{answer:?}");
        assert_eq!((place.current(), place.previous()), (good.clone(), format!("{bad}\n")));
        fs::remove_file(place.dir.path(&list)).unwrap();
    }
    let answer = back();
    assert!(answer.code == 0 && answer.stderr == format!("{used}none, the published copies hold no list\n"), "{answer:?}");
    assert_eq!(place.current(), bad);
}

#[test]
fn the_kits_own_list_names_the_copy_that_went_live_after_its_cancel() {
    let list = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../faulty-copies.json")).unwrap();
    let marked: std::collections::BTreeMap<String, String> = serde_json::from_str(&list).unwrap();
    assert!(marked.contains_key("35beda50") && marked.values().all(|fault| !fault.is_empty()), "{marked:?}");
}
