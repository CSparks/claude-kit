//! The build shims: which calls this program carries out and which go to the Node runner.
#![cfg(windows)]

mod support;

use std::path::Path;
use std::process::{Command, Output};

use support::{kit_root, Fixture};

const PROGRAM: &str = env!("CARGO_BIN_EXE_kit-build");
/// Printed by this program when it stands in for node: the first word it then gets is a script, no command of its own.
const NODE_STARTED: &str = "usage: kit-build";
const TOOLS: [&str; 3] = ["cargo", "cargo-nextest", "cargo-ndk"];

/// The call as the shim makes it, with a program in node's place that tells it was started.
fn by_shim(at: &Fixture, cwd: &str, args: &[&str]) -> (String, Option<i32>) {
    let mut run = Command::new(PROGRAM);
    run.args(["--kit", &kit_root(), "--node", PROGRAM, "--shim"]).args(args).current_dir(cwd).env_clear().envs(at.env.iter());
    let Output { stdout, stderr, status } = run.output().expect("started");
    (String::from_utf8_lossy(&stdout).into_owned() + &String::from_utf8_lossy(&stderr), status.code())
}

#[test]
fn a_call_that_compiles_nothing_starts_no_node_in_any_project() {
    let at = Fixture::new("shim-plain", 4);
    let game = at.game();
    at.write("budget.json", r#"{ "runner": "node" }"#);
    let (said, code) = by_shim(&at, &game, &["cargo", "--version"]);
    assert!(code == Some(0) && said.starts_with("cargo 1."), "{said}");
    assert!(at.log().is_empty());
}

#[test]
fn a_build_is_this_programs_unless_the_budget_file_names_node() {
    let at = Fixture::new("shim-runner", 4);
    let game = at.game();
    for args in [&["cargo", "check"][..], &["cargo", "clippy", "--version"], &["cargo", "clean"]] {
        let (said, code) = by_shim(&at, &game, args);
        assert!(!said.contains(NODE_STARTED) && code == Some(0), "{args:?}: {said}");
    }
    assert!(at.log().iter().any(|line| line["event"] == "end"));
    at.write("budget.json", &serde_json::json!({ "runner": { (game.as_str()): "node" } }).to_string());
    for args in [["cargo", "check"], ["cargo", "rustc"]] {
        let (said, code) = by_shim(&at, &game, &args);
        assert!(said.contains(NODE_STARTED) && code == Some(64), "{args:?}: {said}");
    }
    let (said, code) = by_shim(&at, &game, &["cargo", "clean"]);
    assert!(!said.contains(NODE_STARTED) && code == Some(0), "a clean is judged here: {said}");
}

/// `run` ends as cargo, or the tool that starts it, ends on a word it does not know, which it names as it got it.
fn is_refused_by_the_tool(at: &Fixture, mut run: Command, cwd: &str) -> bool {
    // Compiles nothing, so no budget is asked for.
    run.args(["metadata", "--format-version", "1", "--no-such (word)"]).current_dir(cwd).env_clear().envs(at.env.iter());
    let ran = run.output().expect("started");
    let said = String::from_utf8_lossy(&ran.stderr);
    said.contains("--no-such (word)") && ran.status.code() == Some(1)
}

fn shims(at: &Fixture) -> [Command; 2] {
    let mut from_sh = Command::new("sh");
    from_sh.arg(at.path("kit/bin/build-shims/cargo"));
    [from_sh, Command::new(at.path("kit/bin/build-shims/cargo.cmd"))]
}

fn copy_shims(at: &Fixture) {
    let shims = Path::new(&kit_root()).join("bin").join("build-shims");
    for name in TOOLS.iter().flat_map(|tool| [tool.to_string(), format!("{tool}.cmd")]) {
        at.write(&format!("kit/bin/build-shims/{name}"), &std::fs::read_to_string(shims.join(&name)).expect("a shim"));
    }
    at.write("kit/scripts/broker/build-run.mjs", "");
}

#[test]
fn the_shims_start_the_program_beside_them() {
    let at = Fixture::new("shim files", 4);
    let game = at.game();
    copy_shims(&at);
    std::fs::copy(PROGRAM, at.path("kit/bin/kit-build.exe")).expect("copied");
    for run in shims(&at) {
        assert!(is_refused_by_the_tool(&at, run, &game));
    }
    // Stopped by the program ahead of any search for the tool, in its own words.
    for tool in &TOOLS[1..] {
        let mut from_sh = Command::new("sh");
        from_sh.arg(at.path(&format!("kit/bin/build-shims/{tool}")));
        for mut run in [from_sh, Command::new(at.path(&format!("kit/bin/build-shims/{tool}.cmd")))] {
            let ran = run.current_dir(&game).env_clear().envs(at.env.iter()).env("CLAUDE_KIT_SHIM_DEPTH", "6").output().expect("started");
            let said = String::from_utf8_lossy(&ran.stderr);
            assert!(said.contains(&format!("{tool}: the build shim has started itself")) && ran.status.code() == Some(126), "{tool}: {said}");
        }
    }
}

#[test]
fn a_checkout_without_the_program_takes_the_published_one() {
    let mut at = Fixture::new("shim published", 4);
    let game = at.game();
    copy_shims(&at);
    let home = at.env.home_dir();
    for (name, folder) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
        if at.env.get(name).is_none() {
            at.env.set(name, &Path::new(&home).join(folder).to_string_lossy());
        }
    }
    for name in ["HOME", "USERPROFILE"] {
        at.env.set(name, &at.path("home"));
    }
    std::fs::create_dir_all(at.path("home/.claude/claude-kit-runtime/current/bin")).expect("a runtime");
    std::fs::copy(PROGRAM, at.path("home/.claude/claude-kit-runtime/current/bin/kit-build.exe")).expect("copied");
    for run in shims(&at) {
        assert!(is_refused_by_the_tool(&at, run, &game));
    }
}
