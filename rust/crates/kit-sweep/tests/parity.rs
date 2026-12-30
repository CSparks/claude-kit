//! The sweep and the JavaScript one (scripts/build-sweep.mjs) on the same machine, made twice: they delete the same files, leave
//! the same files and write the same records.
#![cfg(windows)]

mod support;

use std::fs::File;
use std::process::{Child, Stdio};

use kit_base::start;
use kit_sweep::ledger::Ledger;
use kit_sweep::stat::exists;
use serde_json::{json, Value};
use support::{settled, Unit, World};

const WAIT_ENV: &str = "KIT_SWEEP_TEST_WAITS";
const APP: &str = "app/target/debug";

fn hash(n: u32) -> String {
    format!("{n:016x}")
}

fn session(n: u32) -> String {
    format!("game-{n:013}")
}

/// Runs on its own only when [`a_program`] starts a copy of this test program.
#[test]
fn a_program_that_waits() {
    if std::env::var_os(WAIT_ENV).is_some() {
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}

/// A program that runs from `path` until its input ends.
fn a_program(path: &str) -> Child {
    std::fs::copy(std::env::current_exe().unwrap(), path).unwrap();
    let mut program = start::hidden(path);
    program.args(["--exact", "a_program_that_waits"]).env(WAIT_ENV, "1").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    program.spawn().unwrap()
}

fn a_crate(world: &World, name: &str) {
    world.write(&format!("{name}/Cargo.toml"), "[package]\n");
}

/// A project's own build folder with a thing of every kind, no two of one age.
fn an_app(world: &World) {
    a_crate(world, "app");
    world.build_folder("app/target", "debug");
    let unit = |of_crate: &str, file: &str, n: u32, days: f64, read_days: f64, files: &[(&str, usize)]| {
        let files: Vec<(String, usize)> = files.iter().map(|(name, size)| (name.replace('#', &hash(n)), *size)).collect();
        let files: Vec<(&str, usize)> = files.iter().map(|(name, size)| (name.as_str(), *size)).collect();
        world.unit(APP, &Unit { of_crate, file, hash: &hash(n), days, read_days }, &files);
    };
    unit("serde", "lib-serde", 1, 30.5, 30.5, &[("deps/libserde-#.rlib", 5000), ("deps/libserde-#.rmeta", 900), ("deps/serde-#.d", 40)]);
    unit("libc", "lib-libc", 2, 30.5, 2.5, &[("deps/liblibc-#.rlib", 4000)]);
    unit("game", "bin-game", 3, 9.5, 9.5, &[("deps/game-#.exe", 7000), ("deps/game-#.pdb", 3000)]);
    unit("game", "test-lib-game", 4, 9.6, 9.6, &[("deps/game-#.exe", 6000)]);
    unit("shown", "example-shown", 5, 12.5, 12.5, &[("examples/shown-#.exe", 6500), ("examples/libasset-#.dll", 300)]);
    unit("game", "build-script-build-script-build", 6, 20.5, 20.5, &[("build/game-#/build-script-build.exe", 2500), ("build/game-#/out/made.rs", 70)]);
    unit("fresh", "lib-fresh", 7, 0.02, 0.02, &[("deps/libfresh-#.rlib", 800)]);
    for (n, days) in [(1, 11.5), (2, 5.5), (3, 0.3), (4, 0.01)] {
        world.session(APP, &session(n), days, 2000);
    }
    world.session(APP, "other-aaaaaaaaaaaaa", 6.5, 1500);
    // Cargo's program under its own name is a second name of the unit's file; the next one was copied there by hand.
    std::fs::hard_link(world.at(&format!("{APP}/deps/game-{}.exe", hash(3))), world.at(&format!("{APP}/game.exe"))).unwrap();
    std::fs::hard_link(world.at(&format!("{APP}/deps/game-{}.exe", hash(4))), world.at(&format!("{APP}/deps/copy-{}.exe", hash(4)))).unwrap();
    for (name, size) in [("game.d", 30), ("play-by-hand.exe", 1111), ("deps/helper.dll", 222), ("deps/libunclaimed-ffffffffffffffff.rlib", 333), ("incremental/notes.txt", 44), ("shots/one.png", 555)] {
        world.put(&format!("{APP}/{name}"), &vec![b'x'; size], 33.5);
    }
    world.age_folders(&world.at(&format!("{APP}/build")), 20.5);
}

/// A second build folder of a project in git, unused for `days`.
fn a_lane(world: &World, dir: &str, days: f64) {
    world.build_folder(dir, "debug");
    let profile = format!("{dir}/debug");
    world.unit(&profile, &Unit { of_crate: "old", file: "lib-old", hash: &hash(21), days, read_days: days }, &[(&format!("deps/libold-{}.rlib", hash(21)), 1700)]);
    world.session(&profile, "old-aaaaaaaaaaaaa", days, 600);
    world.age_folders(&world.at(dir), days);
}

fn a_repository(world: &World, name: &str) {
    a_crate(world, name);
    assert!(start::hidden("git").args(["init", "-q"]).current_dir(world.at(name)).status().unwrap().success());
}

/// What a side did: its receipt, what is left and what it wrote down.
#[derive(Debug, PartialEq)]
struct Done {
    receipt: Value,
    left: Vec<String>,
    ledger: Vec<(String, Value)>,
}

/// Makes the machine for each side in turn, has it sweep, and compares; gives what was deleted and the receipt.
fn same<T>(world: &World, words: &[&str], make: impl Fn(&World) -> T) -> (Vec<String>, Value) {
    let mut before = Vec::new();
    let mut run = |sweep: &dyn Fn(&World) -> Value| {
        world.empty();
        let kept_alive = make(world);
        before = world.left();
        let receipt = settled(&sweep(world));
        drop(kept_alive);
        let ledger = world.ledger().into_iter().filter(|(name, _)| !name.starts_with("note-")).map(|(name, value)| (name, settled(&value))).collect();
        Done { receipt, left: world.left(), ledger }
    };
    let old = run(&|world| world.old_side(words));
    let new = run(&|world| world.new_side(words));
    assert_eq!(new.receipt, old.receipt, "the receipts");
    assert_eq!(new.left, old.left, "the files left");
    assert_eq!(new.ledger, old.ledger, "the ledgers");
    let deleted = before.into_iter().filter(|name| new.left.binary_search(name).is_err()).collect();
    (deleted, new.receipt)
}

fn names(paths: &[String], of: &str) -> bool {
    paths.iter().any(|path| path.contains(of))
}

#[test]
fn a_drive_past_its_cap_loses_the_same_things() {
    let world = World::new("cap");
    let run = |cap: f64| {
        let make = |world: &World| {
            an_app(world);
            world.limits(cap, json!({}));
        };
        same(&world, &[&world.at(""), "--json"], make)
    };
    let (all, receipt) = run(1.0);
    assert!(receipt["removed"].as_u64() > Some(8) && receipt["drives"][0]["cut"].is_null(), "{receipt}");
    for gone in [format!("libserde-{}.rlib", hash(1)), format!("deps/game-{}.exe", hash(3)), format!("game-{}/out/made.rs", hash(6)), session(1), session(3), "libasset".to_string()] {
        assert!(names(&all, &gone), "{gone} goes");
    }
    for stays in ["play-by-hand.exe", "helper.dll", "ffffffffffffffff", "notes.txt", "one.png", "libfresh", &session(4), "debug/game.exe"] {
        assert!(!names(&all, stays), "{stays} stays");
    }
    // Enough for some of it: the order decides.
    for cap in [20_000.0, 30_000.0, 38_000.0] {
        let (some, _) = run(cap);
        assert!(!some.is_empty() && some.len() < all.len(), "{cap}: {some:?}");
        assert!(names(&some, &session(1)));
    }
    let (none, _) = run(1e9);
    assert!(!names(&none, "libserde"), "{none:?}");
}

#[test]
fn a_drive_that_tells_no_last_use_is_judged_by_what_was_built() {
    let world = World::new("no-access-times");
    let make = |world: &World| {
        an_app(world);
        world.limits(25_000.0, json!({}));
        let drive = &world.base[..2];
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        Ledger::of(&world.env).patch_drive(drive, json!({ "accessTimes": false, "probedAt": now }));
    };
    let (deleted, _) = same(&world, &[&world.at(""), "--json"], make);
    assert!(!deleted.is_empty());
}

#[test]
fn whole_folders_go_when_nobody_used_them_and_nothing_else_lies_in_them() {
    let world = World::new("idle");
    let make = |world: &World| {
        a_repository(world, "tool");
        a_lane(world, "tool/target", 40.5);
        a_lane(world, "tool/target-old", 30.5);
        a_lane(world, "tool/target-old/lane", 30.5);
        world.age_folders(&world.at("tool/target-old"), 30.5);
        a_lane(world, "tool/target-week", 7.5);
        a_lane(world, "tool/target-notes", 30.5);
        world.put("tool/target-notes/notes.txt", b"mine", 30.5);
        world.age_folders(&world.at("tool/target-notes"), 30.5);
        a_lane(world, "tool/out", 30.5);
        a_lane(world, "loose/target-x", 30.5);
        world.limits(1e9, json!({}));
    };
    let (deleted, receipt) = same(&world, &[&world.at(""), "--json"], make);
    assert_eq!(receipt["wholeDirs"], 1, "{receipt}");
    assert!(names(&deleted, "tool/target-old/lane") && deleted.iter().all(|path| path.starts_with("tool/target-old")), "{deleted:?}");
}

#[test]
fn a_held_an_unsigned_and_a_locked_folder_stay_and_one_in_use_gives_old_cache_alone() {
    let world = World::new("spared");
    let make = |world: &World| {
        for name in ["held", "locked", "busy", "plain"] {
            a_crate(world, name);
            a_lane(world, &format!("{name}/target"), 20.5);
        }
        world.session("busy/target/debug", "old-bbbbbbbbbbbbb", 3.5, 700);
        world.session("busy/target/debug", "old-ccccccccccccc", 0.1, 700);
        a_lane(world, "odd/build-out", 20.5);
        std::fs::remove_file(world.at("odd/build-out/CACHEDIR.TAG")).unwrap();
        std::fs::write(format!("{}/home/build-sweep-holds.txt", world.base), format!("# mine\n{} | keep it | 2026-01-01\n", world.at("held"))).unwrap();
        world.hold("busy/target");
        world.limits(1.0, json!({}));
        let lock = File::options().read(true).write(true).open(world.at("locked/target/debug/.cargo-lock")).unwrap();
        lock.try_lock().unwrap();
        lock
    };
    let (deleted, receipt) = same(&world, &[&world.at(""), "--json"], make);
    let from = |name: &str| deleted.iter().filter(|path| path.starts_with(name)).count();
    assert_eq!((from("held"), from("locked"), from("odd")), (0, 0, 0), "{deleted:?}");
    assert!(from("plain") > 0 && names(&deleted, "busy/target/debug/incremental/old-aaaaaaaaaaaaa"));
    assert!(!names(&deleted, "old-ccccccccccccc") && !names(&deleted, "busy/target/debug/deps"), "{deleted:?}");
    assert_eq!((receipt["held"][0]["reason"].as_str(), receipt["unverifiedDirs"][0]["project"].as_str()), (Some("keep it"), Some("odd")));
}

#[test]
fn what_a_running_program_needs_stays() {
    struct Runs(Child);
    impl Drop for Runs {
        fn drop(&mut self) {
            drop(self.0.stdin.take());
            self.0.wait().unwrap();
        }
    }
    let world = World::new("runs");
    let make = |world: &World| {
        an_app(world);
        world.limits(1.0, json!({}));
        let path = world.at(&format!("{APP}/deps/game-{}.exe", hash(4)));
        std::fs::remove_file(&path).unwrap();
        let program = a_program(&path);
        // The copy is as old as the file it stands for.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| world.age(&path, 9.6, 9.6)));
        Runs(program)
    };
    let (deleted, _) = same(&world, &[&world.at(""), "--json"], make);
    assert!(!names(&deleted, &format!("deps/game-{}.exe", hash(4))) && !names(&deleted, "libasset"), "{deleted:?}");
    assert!(names(&deleted, "libserde"));
}

#[test]
fn a_moved_profile_folder_is_swept_and_no_other_link_is_followed() {
    let world = World::new("links");
    let link = |from: &str, to: &str| {
        let made = start::hidden("cmd").args(["/c", "mklink", "/J", from, to]).stdout(Stdio::null()).status().unwrap();
        assert!(made.success());
    };
    let make = |world: &World| {
        an_app(world);
        a_lane(world, "fast/far-target", 25.5);
        world.write("source/src/main.rs", "fn main() {}");
        link(&world.at("app/target/release"), &world.at("fast/far-target/debug"));
        link(&world.at(&format!("{APP}/deps/linked-{}", hash(9))), &world.at("source"));
        link(&world.at(&format!("{APP}/incremental/linked-aaaaaaaaaaaaa")), &world.at("source"));
        world.limits(1.0, json!({}));
    };
    // The moved folder lies outside the root that is swept: only the link leads to it.
    let (deleted, receipt) = same(&world, &[&world.at("app"), "--json"], make);
    assert!(names(&deleted, "fast/far-target/debug/deps/libold"), "{deleted:?}");
    assert!(!names(&deleted, "main.rs") && !names(&deleted, "linked-"), "{deleted:?}");
    assert!(receipt["drives"][0]["rows"].as_array().unwrap().iter().any(|row| row["folder"].as_str().unwrap().ends_with("app/target/release")), "{receipt}");
}

#[test]
fn a_preview_names_the_same_paths_and_deletes_none() {
    let world = World::new("preview");
    let make = |world: &World| {
        an_app(world);
        a_repository(world, "tool");
        a_lane(world, "tool/target-old", 30.5);
        world.limits(15_000.0, json!({}));
    };
    let (deleted, receipt) = same(&world, &[&world.at(""), "--dry-run", "--json"], make);
    assert!(deleted.is_empty() && receipt["drives"][0]["items"].as_array().unwrap().len() > 5, "{receipt}");
}

#[test]
fn the_lines_of_the_build_shim_do_the_same() {
    let world = World::new("shim");
    let make = |cap: f64| {
        move |world: &World| {
            an_app(world);
            a_repository(world, "tool");
            a_lane(world, "tool/target-old", 30.5);
            a_repository(world, "out");
            a_lane(world, "out/target", 30.5);
            world.registry(&json!({ "projects": { "app": world.at("app"), "tool": world.at("tool"), "out": world.at("out") }, "excluded": [world.at("out")] }));
            world.limits(cap, json!({}));
        }
    };
    let built = world.at("app/target");
    // The first build on a machine with no ledger puts its folder on record, so no walk finds the other one.
    let (deleted, receipt) = same(&world, &["--after-build", &built, "--json"], make(12_000.0));
    assert_eq!((receipt["trigger"].as_str(), receipt["buildDirs"].as_u64(), receipt["wholeDirs"].as_u64()), (Some("after-build"), Some(1), Some(0)));
    assert!(names(&deleted, &session(1)));
    let (deleted, receipt) = same(&world, &["--check", "--json"], make(1.0));
    assert_eq!((receipt["buildDirs"].as_u64(), receipt["walked"].as_bool()), (Some(2), Some(true)), "an excluded project is not looked at");
    assert!(names(&deleted, "tool/target-old/debug/deps/libold") && !deleted.iter().any(|path| path.starts_with("out/")), "{deleted:?}");
    // Within its limits a build is only measured, and an excluded or unknown folder is not even that.
    let (deleted, receipt) = same(&world, &["--after-build", &built, "--json"], make(1e9));
    assert!(deleted.is_empty() && receipt["drives"][0]["output"].as_u64() > Some(40_000), "{deleted:?}");
    for folder in ["out/target", "app"] {
        let (deleted, receipt) = same(&world, &["--after-build", &world.at(folder), "--json"], make(1.0));
        assert!(deleted.is_empty() && receipt.is_null() && !exists(&format!("{}/home/claude-kit-build-storage", world.base)));
    }
}
