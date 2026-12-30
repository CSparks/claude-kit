//! What a file says is kept from one question to the next and read again once the file changed.

use std::time::{Duration, Instant, SystemTime};

use hook_core::testing::TempDir;
use kit_base::Env;
use kit_store::command::Call;

/// Its registry of frameworks says which submodules are read too.
const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

fn asked(line: &[&str], cwd: &str) -> String {
    let words = line.iter().map(|word| (*word).to_string()).collect();
    kit_graph::run(&Call::new(words, cwd.to_string(), Env::from_process(), KIT.to_string(), 0)).expect("an answer").stdout
}

fn write_long_ago(dir: &TempDir, path: &str, text: &str, ago: u64) {
    dir.write(path, text);
    let file = std::fs::File::options().write(true).open(dir.path(path)).expect("open");
    file.set_modified(SystemTime::now() - Duration::from_secs(ago)).expect("a time");
}

#[test]
fn a_changed_file_is_read_again_and_a_kept_one_has_the_path_of_the_root_asked_about() {
    let dir = TempDir::new("kept");
    write_long_ago(&dir, "app/a.rs", "fn one() {}\n", 90);
    let surface = |cwd: &str, path: &str| asked(&["--query", "surface", path], &dir.path(cwd));
    assert!(surface(".", "app/a.rs").contains("\"one\""));
    assert!(surface("app", "a.rs").contains("\"one\""));
    assert!(asked(&["--query", "defines", "one"], &dir.path("app")).contains("\"a.rs\""));
    write_long_ago(&dir, "app/a.rs", "fn two() {}\n", 60);
    assert!(surface(".", "app/a.rs").contains("\"two\""));
    std::fs::remove_file(dir.path("app/a.rs")).expect("removed");
    assert_eq!(surface(".", "app/a.rs").trim(), "[]");
}

/// `KIT_PARITY_CWD=<checkout> cargo test -p kit-graph --test kept -- --ignored --nocapture`
#[test]
#[ignore = "reads the checkout KIT_PARITY_CWD names"]
fn the_time_of_a_question_about_a_real_project() {
    let cwd = std::env::var("KIT_PARITY_CWD").expect("KIT_PARITY_CWD names a checkout");
    for line in [&["--query", "defines", "main"], &["--query", "defines", "main"], &["--query", "defines", "new"], &["--query", "importers-of", "Cargo.toml"]] {
        let start = Instant::now();
        let told = asked(line, &cwd);
        println!("{line:?}: {} ms, {} letters", start.elapsed().as_millis(), told.len());
    }
}
