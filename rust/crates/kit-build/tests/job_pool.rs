//! Real cargo takes its width from the runner's job pool, over any job count its environment names, and follows it up.
#![cfg(windows)]

mod support;

use std::process::Command;

use kit_broker::builds::build_run::find_real;
use kit_build::job_pool::{JobPool, MAKEFLAGS_ENV};
use support::{kit_root, Fixture};

const CRATES: usize = 4;
/// Each build script says it started, waits, and says it ended.
const SCRIPT: &str = "use std::io::Write;\nfn main() {\n    let log = std::env::var(\"SPANS\").unwrap();\n    let say = |word: &str| writeln!(std::fs::File::options().append(true).create(true).open(&log).unwrap(), \"{word}\").unwrap();\n    say(\"start\");\n    std::thread::sleep(std::time::Duration::from_millis(700));\n    say(\"end\");\n}\n";

fn workspace(at: &Fixture) -> String {
    for n in 0..CRATES {
        at.write(&format!("many/part{n}/Cargo.toml"), &format!("[package]\nname = \"part{n}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"));
        at.write(&format!("many/part{n}/build.rs"), SCRIPT);
        at.write(&format!("many/part{n}/src/lib.rs"), "");
    }
    at.write("many/Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\"part*\"]\n");
    at.path("many")
}

/// The most build scripts that ran at once, and what cargo said.
fn most_at_once(at: &Fixture, cwd: &str, pool: &JobPool, target: &str) -> (usize, String) {
    let log = at.path(&format!("{target}.spans"));
    let mut run = Command::new(find_real("cargo", &at.env, &kit_root(), cwd).expect("the real cargo"));
    run.args(["build", "--target-dir", target]).current_dir(cwd).env_clear().envs(at.env.iter());
    // A job count of one, which the pool overrules.
    let ran = run.env("CARGO_BUILD_JOBS", "1").env(MAKEFLAGS_ENV, pool.makeflags()).env("SPANS", &log).output().unwrap();
    let said = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(ran.status.success(), "{said}");
    let (mut now, mut most) = (0, 0);
    for line in std::fs::read_to_string(&log).unwrap().lines() {
        now = if line == "start" { now + 1 } else { now - 1 };
        most = most.max(now);
    }
    (most, said)
}

#[test]
fn cargo_is_as_wide_as_the_pool_and_follows_it_up_and_down() {
    let at = Fixture::new("pool", 8);
    let cwd = workspace(&at);
    let mut pool = JobPool::new(1, CRATES as i64).unwrap();
    let (narrow, said) = most_at_once(&at, &cwd, &pool, "narrow");
    assert_eq!(narrow, 1, "{said}");
    pool.resize(CRATES as i64);
    let (wide, said) = most_at_once(&at, &cwd, &pool, "wide");
    assert_eq!(wide, CRATES, "{said}");
    assert!(!said.contains("warning"), "{said}");
    pool.resize(1);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(most_at_once(&at, &cwd, &pool, "again").0, 1);
}
