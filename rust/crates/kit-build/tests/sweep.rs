//! The build folder is measured after a build, by this program itself where no service answers. No Node takes part.
#![cfg(windows)]

mod support;

use support::{kit_root, until, Fixture};

const LEDGER: &str = "sweep/claude-kit-build-storage";

/// A machine whose one project is `game`, with a ledger of its own and no service, and that project's folder.
fn machine(name: &str) -> (Fixture, String) {
    let mut at = Fixture::new(name, 4);
    let game = at.game();
    let registry = at.write("registry.json", &serde_json::json!({ "projects": { "game": game } }).to_string());
    at.write("sweep/claude-kit-build-storage.json", r#"{"mode":"enforce"}"#);
    for (name, value) in [("CLAUDE_KIT_SWEEP_HOME", at.path("sweep")), ("CLAUDE_KIT_REGISTRY", registry), ("CLAUDE_KIT_HOOK_SERVICE_DIR", at.path("service"))] {
        at.env.set(name, &value);
    }
    (at, game)
}

#[test]
fn a_build_on_a_drive_under_its_floor_clears_old_output_first_and_does_not_start_without_room() {
    let (at, game) = machine("floor");
    assert!(at.rust(&game, &["build"]).output().unwrap().status.success());
    until("the folder is measured", || at.names_in(LEDGER).iter().any(|name| name.starts_with("measure-")));
    until("the sweep has ended", || !at.names_in(LEDGER).iter().any(|name| name == "sweep.lock"));
    let build = |config: &str| {
        at.write("sweep/claude-kit-build-storage.json", config);
        at.write("game/src/lib.rs", &format!("{}// {config}\n", support::GAME_LIB));
        let ran = at.rust(&game, &["build"]).output().unwrap();
        (ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned())
    };
    // More than any drive holds.
    let (code, said) = build(r#"{"mode":"enforce","floorGb":1000000000}"#);
    assert!(code == Some(64) && said.contains("clearing the least recently used build output first") && !said.contains("Compiling"), "{said}");
    assert!(said.contains("NOT BUILT: not started: drive ") && said.contains("build output there: game "), "{said}");
    let (code, said) = build(r#"{"mode":"report","floorGb":1000000000}"#);
    assert!(code == Some(0) && said.contains("warning: drive ") && said.contains("Compiling"), "{said}");
}

#[test]
fn a_build_has_its_folder_measured_without_node() {
    let (at, game) = machine("sweep");
    let mut build = std::process::Command::new(env!("CARGO_BIN_EXE_kit-build"));
    build.args(["--kit", &kit_root(), "--node", "D:/no-such/node.exe", "cargo", "build"]).current_dir(&game).env_clear().envs(at.env.iter());
    let out = build.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let measured = || at.names_in(LEDGER).iter().any(|name| name.starts_with("measure-"));
    until("the folder is measured", measured);
    until("the sweep has ended", || !at.names_in(LEDGER).iter().any(|name| name == "sweep.lock"));

    let run = |words: &[&str]| std::process::Command::new(env!("CARGO_BIN_EXE_kit-build")).arg("sweep").args(words).env_clear().envs(at.env.iter()).output().unwrap();
    let checked = run(&["--check", "--json"]);
    let receipt: serde_json::Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert!(receipt["profiles"] == 1 && receipt["removed"] == 0 && receipt["drives"][0]["output"].as_u64() > Some(0), "{receipt}");
    assert_eq!(run(&["--no-such-word"]).status.code(), Some(64));

    // As the daily task starts it.
    let mut task = kit_base::start::hidden("conhost.exe");
    // The host ends its program when its input ends.
    task.args(["--headless", env!("CARGO_BIN_EXE_kit-build"), "sweep", "--nightly"]).stdin(std::process::Stdio::piped()).env_clear().envs(at.env.iter());
    let mut task = task.stdout(std::process::Stdio::null()).spawn().unwrap();
    let input = task.stdin.take();
    until("the daily job has ended", || task.try_wait().unwrap().is_some());
    drop(input);
    let log = std::fs::read_to_string(at.path("sweep/build-sweep.log")).unwrap();
    assert!(log.contains(r#""trigger":"nightly""#) && log.contains(r#""walked":true"#), "{log}");
}
