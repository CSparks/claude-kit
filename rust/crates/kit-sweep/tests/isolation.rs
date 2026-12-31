mod support;

use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use support::World;

#[cfg(windows)]
#[test]
fn locked_second_artifact_reports_partial_bytes() {
    use std::os::windows::fs::OpenOptionsExt;
    let world = World::new("partial");
    world.a_crate("app");
    world.build_folder("app/target", "debug");
    let unit = support::Unit { of_crate: "old", file: "lib-old", hash: "aaaaaaaaaaaaaaaa", days: 5.0, read_days: 5.0 };
    let first = "deps/libold-aaaaaaaaaaaaaaaa.rlib";
    let second = "examples/old-aaaaaaaaaaaaaaaa.exe";
    world.unit("app/target/debug", &unit, &[(first, 400), (second, 600)]);
    world.limits(1.0, serde_json::json!({}));
    let path = |file: &str| world.at(&format!("app/target/debug/{file}"));
    let _held = std::fs::File::options().read(true).share_mode(3).open(path(second)).unwrap();
    let receipt = world.new_side(&[&world.at(""), "--json"]);
    assert!(!Path::new(&path(first)).exists() && Path::new(&path(second)).exists(), "{receipt}");
    assert_eq!(receipt["failed"], 1);
    assert_eq!(receipt["removed"], 0);
    assert_eq!(receipt["bytes"], 400, "{receipt}");
}

#[test]
fn another_process_holds_the_nested_lane() {
    const KEY: &str = "KIT_TEMP_LANE_TEST";
    if let Ok(profile) = std::env::var(KEY) {
        let _held = kit_sweep::lock::hold_profile(&profile).unwrap();
        println!("locked");
        std::io::stdout().flush().unwrap();
        let mut byte = [0];
        let _ = std::io::stdin().read(&mut byte);
        return;
    }
    let world = World::new("isolation");
    world.a_repository("app");
    world.a_lane("app/target-old", 30.5);
    world.a_lane("app/target-old/lane", 30.5);
    let old = world.at("app/target-old");
    let aside = world.at("app/target-sweep-interrupted");
    world.age_folders(&old, 30.5);
    world.limits(1e9, serde_json::json!({}));
    let call = world.call(&[]);
    let ledger = kit_sweep::ledger::Ledger::of(&call.env);
    ledger.remember_folder(&old);
    let scope = kit_sweep::survey::Scope {
        roots: vec![world.at("")],
        spared: kit_sweep::spared::Spared::new(&[], vec![], &call.cwd),
    };
    let machine = kit_sweep::machine::Machine { env: &call.env, cwd: &call.cwd };
    let survey = scope.survey(&ledger, &machine);
    assert_eq!(survey.profiles.len(), 2);
    let clearing = kit_sweep::clear::Clearing { survey: &survey, machine: &machine, deadline: f64::INFINITY };
    let item = kit_sweep::inventory::Item::new(kit_sweep::inventory::Kind::Folder, &old, vec![old.clone()], 1, 0.0);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "another_process_holds_the_nested_lane", "--nocapture"])
        .env(KEY, world.at("app/target-old/lane/debug"))
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut pipe = std::io::BufReader::new(child.stdout.take().unwrap());
    let ready = pipe.by_ref().lines().any(|line| line.unwrap().contains("locked"));
    assert!(ready);
    let moved = std::fs::rename(&old, &aside);
    eprintln!("rename with nested lock held: {moved:?}");
    if moved.is_ok() {
        std::fs::rename(&aside, &old).unwrap();
    }
    let before = world.left();
    let receipt = clearing.clear(&[item], kit_sweep::machine::now_ms() - 86400000.0, &mut |_| unreachable!()).unwrap();
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    assert_eq!(receipt.blocked.len(), 1, "{receipt:?}");
    assert_eq!(before, world.left());
    std::fs::rename(&old, &aside).unwrap();
    let recovered = world.new_side(&[&world.at(""), "--json", "--walk"]);
    assert_eq!(recovered["wholeDirs"], 1, "{recovered}");
    assert!(!Path::new(&aside).exists());
}
