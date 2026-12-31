//! A build in a target folder others queue for is not held to a low `-j`; one in a folder of its own keeps it.
#![cfg(windows)]

mod support;

use support::Fixture;

const BUDGET: u32 = 8;

#[test]
fn inherited_foreign_output_warns_but_explicit_overrides_are_refused() {
    let at = Fixture::new("inherited-output", BUDGET);
    let game = at.game();
    at.write("Cargo.lock", "");
    at.write(".cargo/config.toml", "[build]\ntarget-dir='target-play'\n");
    let warning = said(&at, &game, &["check"]);
    assert!(warning.contains("warning") && warning.contains("another source tree") && !warning.contains("refused:"), "{warning}");
    let foreign = at.path("target-play");
    for key in ["--target-dir", "CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "--config"] {
        let mut run = at.rust(&game, &["check"]);
        match key {
            "--target-dir" => { run.args([key, &foreign]); }
            "--config" => { run.args([key, &format!("build.target-dir='{foreign}'")]); }
            _ => { run.env(key, &foreign); }
        }
        let out = run.output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(64), "{key}: {err}");
        assert!(err.contains("another source tree"), "{key}: {err}");
    }
}

#[test]
fn member_lock_does_not_override_the_cargo_workspace() {
    let at = Fixture::new("member-lock", BUDGET);
    let game = at.game();
    at.write("Cargo.toml", "[workspace]\nmembers=['game']\nresolver='2'\n");
    at.write("game/Cargo.toml", "[package]\nname='game'\nversion='0.1.0'\nedition='2021'\n");
    at.write("game/Cargo.lock", "");
    let output = said(&at, &game, &["check"]);
    assert!(!output.contains("another source tree"), "{output}");
    assert!(std::path::Path::new(&at.path("target/debug")).is_dir());
}

fn said(at: &Fixture, game: &str, args: &[&str]) -> String {
    let ran = at.rust(game, args).output().expect("cargo");
    let said = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(ran.status.success(), "{said}");
    said
}

#[test]
fn a_low_job_count_is_set_aside_in_the_shared_folder_only() {
    let at = Fixture::new("wide", BUDGET);
    let game = at.game();
    let shared = said(&at, &game, &["check", "-j", "1"]);
    assert!(shared.contains("-j set aside") && !shared.contains("running on 1"), "{shared}");
    let own = said(&at, &game, &["check", "--jobs=1", "--target-dir", "target/own"]);
    assert!(!own.contains("set aside"), "{own}");
    let cores: Vec<i64> = at.log().iter().filter_map(|line| line["cores"].as_i64()).collect();
    assert!(cores.len() == 2 && cores[0] > 1 && cores[1] == 1, "{cores:?}");
}
