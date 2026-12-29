//! A build in a target folder others queue for is not held to a low `-j`; one in a folder of its own keeps it.
#![cfg(windows)]

mod support;

use support::Fixture;

const BUDGET: u32 = 8;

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
