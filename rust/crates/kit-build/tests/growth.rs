//! A running build that keeps every core busy is widened by its runner: real cargo on a workspace whose build scripts
//! take longer than one look of the runner.
#![cfg(windows)]

mod support;

use std::process::Command;

use support::Fixture;

/// Few enough to be sized small, more than that size.
const CRATES: usize = 8;
const SIZED: usize = 6;
const SCRIPT: &str = "use std::io::Write;\nfn main() {\n    let log = std::env::var(\"SPANS\").unwrap();\n    let say = |word: &str| writeln!(std::fs::File::options().append(true).create(true).open(&log).unwrap(), \"{word}\").unwrap();\n    say(\"start\");\n    std::thread::sleep(std::time::Duration::from_secs(9));\n    say(\"end\");\n}\n";

type Runner = fn(&Fixture, &str, &[&str]) -> Command;

fn grows(name: &str, runner: Runner) {
    let at = Fixture::new(&format!("growth-{name}"), 16);
    for n in 0..CRATES {
        at.write(&format!("many/part{n}/Cargo.toml"), &format!("[package]\nname = \"part{n}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"));
        at.write(&format!("many/part{n}/build.rs"), SCRIPT);
        at.write(&format!("many/part{n}/src/lib.rs"), "");
    }
    at.write("many/Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\"part*\"]\n");
    // A folder that has built before.
    at.write("many/target/debug/deps/.keep", "");
    let log = at.path("spans");
    let ran = runner(&at, &at.path("many"), &["build", "--workspace"])
        .env("CARGO_BUILD_JOBS", "12")
        .env("CLAUDE_KIT_BUILD_PROGRAM", env!("CARGO_BIN_EXE_kit-build"))
        .env("SPANS", &log)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(ran.status.success(), "{name}: {said}");
    assert!(said.contains(&format!("sized to {SIZED} for {CRATES} crates")), "{name}: {said}");
    assert!(said.contains("now running on"), "{name}: {said}");
    assert!(!said.contains("warning"), "{name}: {said}");
    let (mut now, mut most) = (0, 0);
    for line in std::fs::read_to_string(&log).unwrap().lines() {
        now = if line == "start" { now + 1 } else { now - 1 };
        most = most.max(now);
    }
    assert_eq!(most, CRATES, "{name}: {said}");
}

#[test]
fn the_rust_runner_widens_a_busy_build() {
    grows("rust", |at, cwd, args| at.rust(cwd, args));
}

#[test]
fn the_node_runner_widens_a_busy_build() {
    grows("node", |at, cwd, args| at.node(cwd, args));
}
