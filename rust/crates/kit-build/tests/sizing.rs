//! How many cores a build asks for follows what its target folder still lacks: real cargo on a crate with dependencies
//! from a vendored registry.
#![cfg(windows)]

mod support;

use std::process::Command;

use support::Fixture;

const DEPENDENCIES: usize = 8;
const ASKED: &str = "12";

/// A package whose dependencies come from a registry, so none of them is a crate of its workspace.
fn game_with_dependencies(at: &Fixture) -> String {
    let mut wanted = String::new();
    for n in 0..DEPENDENCIES {
        let dir = format!("vendor/part{n}");
        at.write(&format!("{dir}/Cargo.toml"), &format!("[package]\nname = \"part{n}\"\nversion = \"1.0.0\"\nedition = \"2021\"\n"));
        at.write(&format!("{dir}/src/lib.rs"), "pub fn part() {}\n");
        at.write(&format!("{dir}/.cargo-checksum.json"), "{\"files\":{},\"package\":null}");
        wanted.push_str(&format!("part{n} = \"1.0.0\"\n"));
    }
    // One that only another platform builds: the folder never holds it.
    at.write("vendor/elsewhere/Cargo.toml", "[package]\nname = \"elsewhere\"\nversion = \"1.0.0\"\nedition = \"2021\"\n");
    at.write("vendor/elsewhere/src/lib.rs", "");
    at.write("vendor/elsewhere/.cargo-checksum.json", "{\"files\":{},\"package\":null}");
    wanted.push_str("[target.'cfg(unix)'.dependencies]\nelsewhere = \"1.0.0\"\n");
    let vendor = at.path("vendor").replace('\\', "/");
    at.write("app/.cargo/config.toml", &format!("[source.crates-io]\nreplace-with = \"here\"\n[source.here]\ndirectory = \"{vendor}\"\n"));
    at.write("app/Cargo.toml", &format!("[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[workspace]\n[dependencies]\n{wanted}"));
    at.write("app/src/lib.rs", "#[test]\nfn runs() {}\n");
    at.path("app")
}

type Runner = fn(&Fixture, &str, &[&str]) -> Command;

const RUNNERS: [(&str, Runner); 2] = [("rust", |at, cwd, args| at.rust(cwd, args)), ("node", |at, cwd, args| at.node(cwd, args))];

/// Runs the call through `runner` and answers with what it said of the width.
fn sized(at: &Fixture, runner: Runner, app: &str, args: &[&str]) -> String {
    let ran = runner(at, app, args).env("CARGO_BUILD_JOBS", ASKED).output().unwrap();
    let said = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(ran.status.success(), "{said}");
    said.lines().filter(|line| line.contains("sized to")).collect()
}

#[test]
fn a_folder_a_check_filled_is_still_cold_for_the_test_build() {
    for (name, runner) in RUNNERS {
        let at = Fixture::new(&format!("check-then-test-{name}"), 16);
        let app = game_with_dependencies(&at);
        assert_eq!(sized(&at, runner, &app, &["check"]), "", "{name}");
        assert_eq!(sized(&at, runner, &app, &["test", "--lib"]), "", "{name}: a check leaves no code of the dependencies");
    }
}

#[test]
fn a_folder_that_holds_every_dependency_asks_for_few_cores() {
    for (name, runner) in RUNNERS {
        let at = Fixture::new(&format!("warm-{name}"), 16);
        let app = game_with_dependencies(&at);
        sized(&at, runner, &app, &["test", "--lib"]);
        for args in [&["test", "--lib"][..], &["check"], &["build"]] {
            assert!(sized(&at, runner, &app, args).contains("sized to 4 for 1 crates"), "{name} {args:?}");
        }
    }
}
