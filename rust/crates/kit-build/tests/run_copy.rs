//! A built program that runs as a copy: the built file stays free, the exit code and the words pass through, and nothing is
//! left behind. No Node takes part.
#![cfg(windows)]

mod support;

use std::path::Path;
use std::process::{Command, Stdio};

use support::{until, Fixture};

/// A program that runs until it is ended, and one that ends at once with the code it is given.
const WAITS: &str = "fn main() {\n    std::fs::write(std::env::args().nth(1).unwrap(), std::env::var(\"CLAUDE_KIT_RUN_PRIORITY\").unwrap_or_default() + \"started\").unwrap();\n    while !std::path::Path::new(&std::env::args().nth(2).unwrap()).exists() {\n        std::thread::sleep(std::time::Duration::from_millis(20));\n    }\n    std::process::exit(7);\n}\n";

fn copies(at: &Fixture, rel: &str) -> Vec<String> {
    at.names_in(rel).into_iter().filter(|name| name.contains(".kitrun-")).collect()
}

#[test]
fn the_built_file_can_be_written_while_its_copy_runs() {
    let at = Fixture::new("run-copy", 4);
    let source = at.write("waits.rs", WAITS);
    let built = at.path("out/waits.exe");
    std::fs::create_dir_all(at.path("out")).unwrap();
    assert!(Command::new("rustc").args([&source, "-o", &built]).status().unwrap().success());
    let left = at.write("out/waits.kitrun-1-old.exe", "a copy of a killed run");
    let (started, may_end) = (at.path("started"), at.path("end"));
    let mut run = Command::new(env!("CARGO_BIN_EXE_kit-build"));
    run.args(["run-copy", &built, &started, &may_end]).env("CLAUDE_KIT_RUN_PRIORITY", "0").stdout(Stdio::null());
    let mut run = run.spawn().unwrap();
    until("the copy starts", || std::fs::read_to_string(&started).is_ok_and(|text| text.ends_with("started")));
    assert_eq!(std::fs::read_to_string(&started).unwrap(), "started", "the variable is not handed on");
    assert!(!Path::new(&left).exists(), "a killed run's copy is gone");
    let running = copies(&at, "out");
    assert!(running.len() == 1 && running[0].starts_with(&format!("waits.kitrun-{}-", run.id())) && running[0].ends_with(".exe"), "{running:?}");
    std::fs::write(&built, "a relink").expect("the built file is free");
    std::fs::write(&may_end, "").unwrap();
    assert_eq!(run.wait().unwrap().code(), Some(7));
    assert!(copies(&at, "out").is_empty());
}

#[test]
fn a_program_that_cannot_start_and_a_call_that_names_none_say_so_by_their_code() {
    let at = Fixture::new("run-copy-none", 4);
    let code = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_kit-build")).args(args).status().unwrap().code();
    assert_eq!((code(&["run-copy"]), code(&["run-copy", &at.path("none.exe")])), (Some(126), Some(126)));
}

#[test]
fn cargo_test_and_cargo_run_start_the_copy_without_node() {
    let at = Fixture::new("run-copy-cargo", 4);
    let game = at.game();
    at.write("game/tests/aim.rs", "#[test]\nfn aims() {\n    println!(\"I am {}\", std::env::current_exe().unwrap().display());\n}\n");
    let call = |args: &[&str]| {
        // The node program is one that does not exist.
        let mut run = Command::new(env!("CARGO_BIN_EXE_kit-build"));
        run.args(["--kit", &support::kit_root(), "--node", "D:/no-such/node.exe", "cargo"]).args(args).current_dir(&game).env_clear().envs(at.env.iter());
        let out = run.output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let (code, said, errors) = call(&["test", "--test", "aim", "--", "--nocapture"]);
    assert_eq!(code, Some(0), "{errors}");
    assert!(said.contains(".kitrun-"), "{said}");
    let (code, said, errors) = call(&["run", "-q"]);
    assert_eq!((code, said.trim()), (Some(7), "played 1"), "{errors}");
    assert!(copies(&at, "game/target/debug").is_empty() && copies(&at, "game/target/debug/deps").is_empty());
}
