//! The cargo shim: which calls it carries out itself and which it gives to the Node runner.
#![cfg(windows)]

mod support;

use std::path::Path;
use std::process::{Command, Output};

use support::{kit_root, Fixture};

const PROGRAM: &str = env!("CARGO_BIN_EXE_kit-build");
/// Printed by this program when it stands in for node: the first word it then gets is a script, no command of its own.
const NODE_STARTED: &str = "usage: kit-build";

/// The call as the shim makes it, with a program in node's place that tells it was started.
fn by_shim(at: &Fixture, cwd: &str, args: &[&str]) -> (String, Option<i32>) {
    let mut run = Command::new(PROGRAM);
    run.args(["--kit", &kit_root(), "--node", PROGRAM, "--shim", "cargo"]).args(args).current_dir(cwd).env_clear().envs(at.env.iter());
    let Output { stdout, stderr, status } = run.output().expect("started");
    (String::from_utf8_lossy(&stdout).into_owned() + &String::from_utf8_lossy(&stderr), status.code())
}

#[test]
fn a_call_that_compiles_nothing_starts_no_node_in_any_project() {
    let at = Fixture::new("shim-plain", 4);
    let game = at.game();
    let (said, code) = by_shim(&at, &game, &["--version"]);
    assert!(code == Some(0) && said.starts_with("cargo 1."), "{said}");
    assert!(at.log().is_empty());
}

#[test]
fn a_build_goes_to_the_runner_the_budget_file_names() {
    let at = Fixture::new("shim-runner", 4);
    let game = at.game();
    for args in [&["check"][..], &["clean"]] {
        let (said, code) = by_shim(&at, &game, args);
        assert!(said.contains(NODE_STARTED) && code == Some(64), "{args:?}: {said}");
    }
    assert!(at.log().is_empty(), "a project's own choice is no hand-over");
    at.write("budget.json", &serde_json::json!({ "runner": { (game.as_str()): "rust" } }).to_string());
    let (said, code) = by_shim(&at, &game, &["check"]);
    assert!(!said.contains(NODE_STARTED) && code == Some(0), "{said}");
    assert!(at.log().iter().any(|line| line["event"] == "end"));
}

#[test]
fn the_shims_start_the_program_beside_them() {
    let at = Fixture::new("shim files", 4);
    let game = at.game();
    let shims = Path::new(&kit_root()).join("bin").join("build-shims");
    for name in ["cargo", "cargo.cmd"] {
        at.write(&format!("kit/bin/build-shims/{name}"), &std::fs::read_to_string(shims.join(name)).expect("a shim"));
    }
    at.write("kit/scripts/broker/build-run.mjs", "");
    std::fs::copy(PROGRAM, at.path("kit/bin/kit-build.exe")).expect("copied");
    let mut from_sh = Command::new("sh");
    from_sh.arg(at.path("kit/bin/build-shims/cargo"));
    for mut run in [from_sh, Command::new(at.path("kit/bin/build-shims/cargo.cmd"))] {
        // Refused by cargo itself, which names the word as it got it and ends with a code of its own.
        run.args(["metadata", "--format-version", "1", "--no-such (word)"]).current_dir(&game).env_clear().envs(at.env.iter());
        let ran = run.output().expect("started");
        let said = String::from_utf8_lossy(&ran.stderr);
        assert!(said.contains("--no-such (word)") && ran.status.code() == Some(1), "{run:?}: {} {said}", ran.status);
    }
}
