//! No link and no parent folder leads the sweep into an excluded tree or a held folder, and no repository starts a program of its
//! own. The JavaScript sweep judged the written path alone: each case shows what it took.
#![cfg(windows)]

mod support;

use kit_store::command::FAILED;
use serde_json::json;
use support::World;

const NIGHTLY: &str = "--json";

/// What each sweep of the same machine deletes: the JavaScript one, then this one.
fn taken(world: &World, words: &[&str], make: &dyn Fn(&World)) -> [Vec<String>; 2] {
    [false, true].map(|is_ours| {
        world.empty();
        make(world);
        let before = world.left();
        if is_ours { world.new_side(words) } else { world.old_side(words) };
        let left = world.left();
        before.into_iter().filter(|name| left.binary_search(name).is_err()).collect()
    })
}

fn from(deleted: &[String], place: &str) -> usize {
    deleted.iter().filter(|path| path.starts_with(place)).count()
}

fn exclude(world: &World, dir: &str) {
    world.registry(&json!({ "projects": {}, "excluded": [world.at(dir)] }));
}

fn hold(world: &World, dir: &str) {
    std::fs::write(format!("{}/home/build-sweep-holds.txt", world.base), format!("{} | mine | 2026-01-01\n", world.at(dir))).unwrap();
}

/// A crate whose release folder is a link to a profile folder in `far`.
fn a_moved_profile(world: &World, far: &str) {
    world.a_crate("app");
    world.a_lane("app/target", 20.5);
    world.a_lane(&format!("{far}/out"), 20.5);
    world.link("app/target/release", &format!("{far}/out/debug"));
    world.limits(1.0, json!({}));
}

#[test]
fn a_link_into_a_spared_folder_is_not_followed() {
    let world = World::new("spared-link");
    let sweep_all = [&world.at("") as &str, NIGHTLY];
    let excluded = |world: &World| {
        a_moved_profile(world, "fleet");
        exclude(world, "fleet");
    };
    let [old, new] = taken(&world, &sweep_all, &excluded);
    assert!(from(&old, "fleet/") > 0, "the fault this closes: {old:?}");
    assert_eq!(from(&new, "fleet/"), 0, "{new:?}");
    assert!(from(&new, "app/target/debug") > 0, "the crate's own output still goes: {new:?}");

    // The hold names the real folder, a profile folder in it, or a link to it.
    for held in ["store/out", "store/out/debug", "store/out/debug/deps", "way-in"] {
        let make = |world: &World| {
            a_moved_profile(world, "store");
            world.link("way-in", "store/out");
            hold(world, held);
        };
        let [_, new] = taken(&world, &sweep_all, &make);
        assert!(new.is_empty(), "{held}: a folder with a held part gives nothing: {new:?}");
    }
}

#[test]
fn a_build_folder_that_is_a_link_is_judged_by_where_it_leads() {
    let world = World::new("spared-root");
    let make = |world: &World| {
        world.a_crate("app");
        world.a_lane("fleet/out", 20.5);
        world.link("app/target", "fleet/out");
        exclude(world, "fleet");
        world.limits(1.0, json!({}));
    };
    let words = ["--after-build", &world.at("app/target"), &world.at("app"), NIGHTLY];
    let [old, new] = taken(&world, &words, &make);
    assert!(from(&old, "fleet/") > 0, "{old:?}");
    assert!(new.is_empty(), "{new:?}");
}

#[test]
fn a_folder_with_a_spared_one_in_it_never_goes_whole() {
    let world = World::new("spared-lane");
    let make = |spare: fn(&World, &str)| {
        move |world: &World| {
            world.a_repository("tool");
            world.a_lane("tool/target-old", 30.5);
            world.a_lane("tool/target-old/lane", 30.5);
            world.a_lane("tool/target-plain", 30.5);
            world.age_folders(&world.at("tool/target-old"), 30.5);
            spare(world, "tool/target-old/lane");
            world.limits(1e9, json!({}));
        }
    };
    let words = [&world.at("") as &str, NIGHTLY];
    let [old, new] = taken(&world, &words, &make(exclude));
    assert!(from(&old, "tool/target-old/lane") > 0, "{old:?}");
    assert_eq!(from(&new, "tool/target-old"), 0, "{new:?}");
    assert!(from(&new, "tool/target-plain") > 0, "an idle folder beside it goes: {new:?}");
    let [_, new] = taken(&world, &words, &make(hold));
    assert_eq!(from(&new, "tool/target-old"), 0, "{new:?}");
}

#[test]
fn a_repository_starts_no_program_of_its_own() {
    let world = World::new("spared-monitor");
    let marker = format!("{}/ran", world.base).replace('\\', "/");
    let make = |world: &World| {
        world.a_repository("tool");
        world.a_lane("tool/target-old", 30.5);
        world.write("tool/kept.txt", "x");
        world.git("tool", &["add", "kept.txt"]);
        world.git("tool", &["config", "core.fsmonitor", &format!("echo ran > '{marker}'; false")]);
        world.limits(1e9, json!({}));
    };
    world.empty();
    make(&world);
    world.git("tool", &["status"]);
    assert!(std::fs::remove_file(&marker).is_ok(), "git alone starts it");
    let receipt = world.new_side(&[&world.at(""), NIGHTLY]);
    assert_eq!(receipt["wholeDirs"], 1, "git was asked, and the folder went: {receipt}");
    assert!(!std::path::Path::new(&marker).exists());
}

#[test]
fn a_folder_with_a_tracked_file_stays_whatever_its_letter_case() {
    let world = World::new("spared-tracked");
    world.a_repository("tool");
    world.a_lane("tool/target-old", 30.5);
    world.git("tool", &["add", "-f", "target-old/CACHEDIR.TAG"]);
    std::fs::rename(world.at("tool/target-old"), world.at("tool/passing")).unwrap();
    std::fs::rename(world.at("tool/passing"), world.at("tool/target-OLD")).unwrap();
    world.age_folders(&world.at("tool/target-OLD"), 30.5);
    world.limits(1e9, json!({}));
    let receipt = world.new_side(&[&world.at(""), NIGHTLY]);
    assert_eq!(receipt["wholeDirs"], 0, "{receipt}");
}

#[test]
fn nothing_goes_while_the_hold_list_cannot_be_read() {
    let world = World::new("spared-list");
    world.a_crate("app");
    world.a_lane("app/target", 20.5);
    world.limits(1.0, json!({}));
    std::fs::create_dir(format!("{}/home/build-sweep-holds.txt", world.base)).unwrap();
    let before = world.left();
    let answer = kit_sweep::command::run(&world.call(&[&world.at(""), NIGHTLY])).unwrap();
    assert_eq!(answer.code, FAILED);
    assert!(answer.stderr.contains("hold list"), "{}", answer.stderr);
    assert_eq!(world.left(), before);
}
