use super::*;
use hook_core::testing::TempDir;
use kit_base::Env;
use kit_store::turn_state::TurnStore;
use serde_json::json;

fn args(command: &str) -> Vec<String> {
    crate_check_args(command).unwrap_or_default()
}

#[test]
fn a_cargo_line_gives_its_compiles() {
    assert_eq!(args("cargo check -p x 2>&1"), ["check", "-p", "x"]);
    assert_eq!(args("timeout 165 cargo +nightly clippy -p y"), ["clippy", "-p", "y"]);
    assert_eq!(args("A=1 cargo test -p z --no-run -- name"), ["check", "-p", "z"]);
    assert_eq!(args("cargo fmt"), Vec::<String>::new());
    assert_eq!(args("echo cargo check"), Vec::<String>::new());
    let both = cargo_compiles("cd a && cargo check && cargo test -p b");
    assert_eq!(both.iter().map(|c| (c.at, c.compile_only)).collect::<Vec<_>>(), [(1, false), (2, true)]);
}

#[test]
fn only_and_joins_keep_the_exit_status() {
    assert!(exit_covers_every_compile("cargo check && cargo build", false));
    assert!(!exit_covers_every_compile("cargo check | tail", false));
    assert!(exit_covers_every_compile("cargo check | tail", true));
    assert!(!exit_covers_every_compile("cargo check; echo done", true));
}

#[test]
fn output_is_read_for_failure_sites_and_kills() {
    let temp = TempDir::new("crate-checks");
    temp.write("src/lib.rs", "");
    temp.write("src/warned.rs", "");
    let output = "warning: unused\n --> src/warned.rs:1:1\nerror[E0425]: no `x`\n --> src/lib.rs:1:15\n";
    let found = error_files(output, &temp.path(""));
    assert_eq!(found.len(), 1);
    assert!(found[0].replace('\\', "/").ends_with("src/lib.rs"));
    let error = "error[E0603]: function `f` is private\n";
    let site = "  --> src/lib.rs:49:54\n   |\n";
    let note = "note: the function `f` is defined here\n  --> src/warned.rs:37:1\n";
    for named in [format!("{error}{site}{note}"), format!("{error}{site}  --> src/warned.rs:37:1\n"), format!("{error}{site}{error}{site}")] {
        assert_eq!(error_files(&named, &temp.path("")), found, "{named}");
    }
    assert!(error_files(&format!("{error}{note}"), &temp.path("")).is_empty(), "a note's line names no failure");
    assert!(outcome_failed(output, true));
    assert!(!outcome_failed("test result: FAILED. error: test failed", true));
    assert!(outcome_failed("error: test failed", false));
    assert!(was_killed("exit=124") && !was_killed("exit=1"));
    assert!(was_link_locked("LINK : fatal error LNK1104") && !was_link_locked("error[E0001]"));
}

#[test]
fn an_edited_crate_is_unverified_until_a_later_check_covers_it() {
    let temp = TempDir::new("crate-unverified");
    temp.write("a/Cargo.toml", "[package]\nname = \"a\"\n");
    temp.write("a/src/lib.rs", "");
    let turns = TurnStore { dir: temp.path("turns"), uid: None, dry_run: false };
    let tree = temp.path("");
    let env = Env::from_process();
    turns.append_record(&tree, "toolwrites", &json!({ "w": "s|a", "p": "a/src/lib.rs", "ts": 10 }));
    let trees = [tree.clone()];
    let ask = |checks: &[CheckRecord]| {
        let query = UnverifiedQuery { uncommitted: Uncommitted::Git, trees: &trees,writer: "s|a", checks, not_after: i64::MAX, since: 0 };
        unverified_crates(&turns, &query, &env)
    };
    assert_eq!(ask(&[]).len(), 1);
    let scope = vec![crate_dir_of(&temp.path("a/src/lib.rs"))];
    let check = |ts, ok, failed: Option<Vec<String>>| CheckRecord { writer: "s|a".into(), ts, ok, scope: scope.clone(), failed, ..CheckRecord::default() };
    assert!(ask(&[check(20, true, None)]).is_empty());
    assert!(ask(&[check(20, false, None)])[0].failed);
    assert!(!ask(&[check(20, false, Some(vec!["other".into()]))])[0].failed);
    assert_eq!(ask(&[check(5, true, None)]).len(), 1);
    assert!(nudge_text(&ask(&[])).contains("no cargo check after your last edit of it"));
    // Another writer's compile counts only when it began after the edit (10) and no own failure came later.
    let other = |from, ts| CheckRecord { writer: "s|b".into(), from, ..check(ts, true, None) };
    assert!(ask(&[other(Some(15), 30)]).is_empty());
    assert_eq!(ask(&[other(Some(5), 30)]).len(), 1, "it began before the edit");
    assert_eq!(ask(&[other(None, 30)]).len(), 1, "its start is unknown");
    assert!(ask(&[other(Some(15), 30), check(40, false, None)])[0].failed);
    assert!(ask(&[check(12, false, None), other(Some(15), 30)]).is_empty());
}
