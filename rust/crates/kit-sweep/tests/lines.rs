//! The lines a person or the daily job sends: what they say, delete and write down.
#![cfg(windows)]

mod support;

use kit_base::{jsjson, start};
use kit_sweep::stat::{exists, join};
use serde_json::{json, Value};
use support::{World, KIT};

fn said(world: &World, words: &[&str]) -> String {
    let answer = kit_sweep::command::run(&world.call(words)).expect("a line of its own");
    assert_eq!(answer.code, 0, "{}", answer.stderr);
    answer.stdout
}

/// What the JavaScript sweep prints for the line.
fn old_text(world: &World, words: &[&str]) -> String {
    let mut node = start::hidden("node");
    node.arg(join(KIT, "scripts/build-sweep.mjs")).args(words).current_dir(join(&world.base, "dev")).env_clear().envs(world.env.iter());
    let out = node.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Without the sizes that other programs of the drive move, and the time of the last look.
fn steady(text: &str) -> Vec<String> {
    let without = |line: &str| {
        let line = line.split_once(" GB free of ").map_or(line, |(_, rest)| rest);
        line.split_once("last look: ").map_or(line, |(kept, _)| kept).to_string()
    };
    text.lines().map(without).collect()
}

fn a_machine(world: &mut World) {
    world.empty();
    world.env.set("CLAUDE_KIT_SWEEP_SCHEDULED", "1");
    for name in ["tool", "game"] {
        world.a_repository(name);
        world.a_lane(&format!("{name}/target"), 20.5);
    }
    world.a_lane("tool/target-old", 30.5);
    world.registry(&json!({ "projects": { "tool": world.at("tool"), "game": world.at("game") } }));
}

#[test]
fn a_receipt_and_the_readout_say_what_the_old_ones_said() {
    let mut world = World::new("said");
    for words in [&["--dry-run"][..], &[]] {
        for cap in [1.0, 1e12] {
            let mut run = |line: &dyn Fn(&World, &[&str]) -> String| {
                a_machine(&mut world);
                world.limits(cap, json!({}));
                (steady(&line(&world, words)), line(&world, &["--status"]))
            };
            let (old, new) = (run(&old_text), run(&said));
            assert!(new.0.len() > 4 && new.0.iter().any(|line| line.contains("last used 30d ago")), "{new:?}");
            assert_eq!(new.0, old.0, "{words:?} {cap}");
            let without_times = |text: &str| -> Vec<String> {
                let cut = |line: &str, at: &str| line.split_once(at).map(|(before, after)| format!("{before}{}", after.split_once("UTC").map_or("", |(_, rest)| rest)));
                steady(text).iter().map(|line| cut(line, "last run ").or_else(|| cut(line, "last cleared ")).unwrap_or(line.clone())).collect()
            };
            assert_eq!(without_times(&new.1), without_times(&old.1), "{words:?} {cap}");
        }
    }
}

#[test]
fn the_daily_job_finds_a_new_folder_deletes_it_and_leaves_its_line_in_the_log() {
    let mut world = World::new("nightly");
    a_machine(&mut world);
    world.limits(1e12, json!({}));
    // Every build so far was in one folder, so no other is on record.
    assert_eq!(said(&world, &["--after-build", &world.at("game/target")]), "");
    let text = said(&world, &["--nightly"]);
    assert!(text.contains("1 whole idle folder") && !text.contains("did not look for new build folders"), "{text}");
    assert!(!exists(&world.at("tool/target-old")) && exists(&world.at("tool/target/debug/deps")));
    let log = std::fs::read_to_string(join(&world.base, "home/build-sweep.log")).unwrap();
    let last: Value = jsjson::parse(log.trim()).unwrap();
    assert_eq!((last["trigger"].as_str(), last["wholeDirs"].as_u64(), last["walked"].as_bool()), (Some("nightly"), Some(1), Some(true)));
    assert!(last["drives"][0]["items"].is_null());
}

#[test]
fn a_line_with_a_word_it_does_not_know_does_nothing() {
    let mut world = World::new("unknown");
    a_machine(&mut world);
    world.limits(1.0, json!({}));
    let before = world.left();
    for words in [&["--daily-suite"][..], &["--after-build"], &["--dry-rnu"]] {
        assert!(kit_sweep::command::run(&world.call(words)).is_none(), "{words:?}");
    }
    assert_eq!(world.left(), before);
}
