use super::*;
use hook_core::testing::{TempDir, TEST_NOW_MS};
use serde_json::json;

const OUTPUT: &str = "    Checking a\nerror[E0425]: cannot find value `x`\n --> src/lib.rs:1:15\nerror: could not compile `a` (lib) due to 1 previous error\n";

struct Fixture {
    temp: TempDir,
    turns: TurnStore,
    holders: Holders,
    env: Env,
    markers: Markers,
}

fn fixture() -> Fixture {
    let temp = TempDir::new("broken-crates");
    temp.write("tree/a/Cargo.toml", "[package]\nname = \"a\"\n");
    temp.write("tree/a/src/lib.rs", "x");
    let turns = TurnStore { dir: temp.path("turns"), uid: None, dry_run: false };
    let holders = Holders { dir: temp.path("holders") };
    let markers = Markers { dir: temp.path("broken") };
    Fixture { turns, holders, env: Env::from_process(), markers, temp }
}

#[test]
fn the_first_error_carries_its_site() {
    assert_eq!(first_error(OUTPUT), "error[E0425]: cannot find value `x` (src/lib.rs:1:15)");
    assert_eq!(first_error("warning: x\nall good"), "");
}

#[test]
fn a_failed_check_marks_the_crate_with_its_writer_until_a_check_passes() {
    let f = fixture();
    let tree = resolve(Style::native(), &f.temp.path("tree"), &[]);
    let file = resolve(Style::native(), &f.temp.path("tree/a/src/lib.rs"), &[]);
    f.turns.append_record(&tree, "toolwrites", &json!({ "w": "s|a", "p": "a/src/lib.rs", "ts": 1, "h": "old" }));
    let files = [file.clone()];
    let trees = [tree.clone()];
    let failure = Failure {
        output: OUTPUT,
        files: &files,
        crates: &[],
        checker: Some("s|b"),
        trees: &trees,
        tree_of: &|_| tree.clone(),
        now_ms: TEST_NOW_MS,
    };
    let written = mark_broken(&f.markers, &failure, &Writers { turns: &f.turns, holders: &f.holders, env: &f.env });
    assert_eq!(written.len(), 1);
    assert_eq!((written[0].writer.as_str(), written[0].since.as_str()), ("s|a", "2026-01-02T03:04:05.678Z"));
    assert_eq!(f.markers.read(TEST_NOW_MS), written);

    let mine = f.markers.broken_for("s|a", TEST_NOW_MS);
    assert!(culprit_text(&mine, TEST_NOW_MS + 90_000).contains("since 03:04Z, 2 min; the check that failed was run by writer s|b"));
    f.markers.mark_told(&mine[0], "s|a");
    assert!(f.markers.broken_for("s|a", TEST_NOW_MS).is_empty());
    assert!(blocked_text(&written, TEST_NOW_MS).contains("last edited by writer s|a"));
    assert!(repairs_own_broken_crate(&f.markers, &file, "s|a", &tree, TEST_NOW_MS));
    assert!(!repairs_own_broken_crate(&f.markers, &file, "s|b", &tree, TEST_NOW_MS));

    let scope = [written[0].crate_dir.clone()];
    assert!(f.markers.clear_covered(&scope, Some(TEST_NOW_MS - 1), TEST_NOW_MS).is_empty());
    assert_eq!(f.markers.clear_covered(&scope, None, TEST_NOW_MS).len(), 1);
    assert!(f.markers.read(TEST_NOW_MS).is_empty());
}

#[test]
fn a_package_that_failed_is_found_among_the_scope() {
    let f = fixture();
    let scope = [f.temp.path("tree/a"), "!x".to_string()];
    assert_eq!(package_crates(OUTPUT, &scope, &f.temp.path("")).len(), 1);
    assert!(package_crates("error: could not compile `a`", &scope, &f.temp.path("")).is_empty());
}
