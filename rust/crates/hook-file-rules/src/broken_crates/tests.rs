use super::*;
use crate::crate_checks::{culprits, record_check, CheckRecord};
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
    let files = [file];
    let trees = [tree.clone()];
    let failure = Failure {
        output: OUTPUT,
        files: &files,
        crates: &[],
        scope: &[],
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

    let scope = [written[0].crate_dir.clone()];
    assert!(f.markers.clear_covered(&scope, Some(TEST_NOW_MS - 1), TEST_NOW_MS).is_empty());
    assert_eq!(f.markers.clear_covered(&scope, None, TEST_NOW_MS).len(), 1);
    assert!(f.markers.read(TEST_NOW_MS).is_empty());
}

/// Two source files of the crate `a`, a pass at 10, and the edits `(writer, file, ts)` on record.
fn crossing(edits: &[(&str, &str, i64)]) -> (Fixture, String) {
    let f = fixture();
    let tree = resolve(Style::native(), &f.temp.path("tree"), &[]);
    f.temp.write("tree/a/src/one.rs", "1");
    f.temp.write("tree/a/src/two.rs", "2");
    let green = CheckRecord { writer: "s|c".into(), ts: 10, ok: true, scope: vec![f.temp.path("tree/a")], ..CheckRecord::default() };
    record_check(&f.turns, &tree, &green, &f.env);
    edits.iter().for_each(|edit| edited(&f, &tree, edit));
    (f, tree)
}

fn edited(f: &Fixture, tree: &str, (writer, file, ts): &(&str, &str, i64)) {
    let record = json!({ "w": writer, "p": format!("a/src/{file}"), "ts": ts, "c": true, "h": "gone" });
    f.turns.append_record(tree, "toolwrites", &record);
}

/// The marker of a failed lib check whose one error is in `file`.
fn failed_in(f: &Fixture, tree: &str, file: &str) -> Marker {
    let files = [resolve(Style::native(), &f.temp.path(&format!("tree/a/src/{file}")), &[])];
    let output = format!("error[E0425]: cannot find value `x`\n --> src/{file}:1:1\nerror: could not compile `a` (lib) due to 1 previous error\n");
    let trees = [tree.to_string()];
    let scope = [f.temp.path("tree/a")];
    let failure = Failure {
        output: &output,
        files: &files,
        crates: &[],
        scope: &scope,
        checker: Some("s|c"),
        trees: &trees,
        tree_of: &|_| tree.to_string(),
        now_ms: TEST_NOW_MS,
    };
    mark_broken(&f.markers, &failure, &Writers { turns: &f.turns, holders: &f.holders, env: &f.env }).remove(0)
}

#[test]
fn two_writers_since_the_last_pass_are_both_named_as_possible() {
    let (f, tree) = crossing(&[("s|a", "one.rs", 20), ("s|b", "two.rs", 30)]);
    let marker = failed_in(&f, &tree, "two.rs");
    assert_eq!((marker.writer.as_str(), marker.candidates.clone()), ("", vec!["s|a".to_string(), "s|b".to_string()]));
    for writer in ["s|a", "s|b"] {
        let mine = f.markers.broken_for(writer, TEST_NOW_MS);
        f.markers.mark_told(&mine[0], writer);
        assert!(f.markers.broken_for(writer, TEST_NOW_MS).is_empty(), "{writer} is told once");
    }
}

#[test]
fn the_editor_of_the_failing_file_is_named_and_the_others_are_not_the_cause() {
    let (f, tree) = crossing(&[("s|a", "one.rs", 20), ("s|b", "two.rs", 30)]);
    let marker = failed_in(&f, &tree, "two.rs");
    assert_eq!(marker.editors, ["s|b"]);
    assert_eq!(f.markers.read(TEST_NOW_MS), [marker.clone()], "it is kept");
    assert!(marker.is_anothers("s|a") && !marker.is_anothers("s|b"));
    let blocked = blocked_text(std::slice::from_ref(&marker), TEST_NOW_MS);
    assert!(blocked.contains("the failing file was edited by writer s|b") && blocked.contains("tell that writer") && !blocked.contains("s|a"), "{blocked}");
    let own = culprit_text(std::slice::from_ref(&marker), TEST_NOW_MS);
    assert!(own.contains("A crate you edited last") && own.contains("Fix it before any other work") && !own.contains("cannot be told"), "{own}");
    let other = anothers_text(&marker);
    assert!(other.contains("edited by writer s|b, not by you") && other.lines().count() == 1, "{other}");
}

#[test]
fn an_error_in_a_file_no_writer_since_the_pass_edited_is_still_put_to_all() {
    let (f, tree) = crossing(&[("s|a", "one.rs", 20), ("s|b", "one.rs", 30)]);
    let marker = failed_in(&f, &tree, "two.rs");
    assert!(marker.editors.is_empty() && !marker.is_anothers("s|a"));
    assert!(blocked_text(std::slice::from_ref(&marker), TEST_NOW_MS).contains("cannot be told"));
    assert!(culprit_text(std::slice::from_ref(&marker), TEST_NOW_MS).contains("cannot be told"));
}

/// Two writers hold edits of a crate and one of them made the example that fails.
#[test]
fn an_example_that_fails_is_its_editors() {
    let (f, tree) = crossing(&[("s|b", "two.rs", 30)]);
    f.temp.write("tree/a/examples/arrive.rs", "t");
    f.turns.append_record(&tree, "toolwrites", &json!({ "w": "s|a", "p": "a/examples/arrive.rs", "ts": 40, "c": true }));
    let output = "error[E0425]: cannot find value `x`\n --> examples/arrive.rs:99:1\nerror: could not compile `a` (example \"arrive\") due to 1 previous error\n";
    let marker = marked(&f, &tree, "examples/arrive.rs", output);
    assert_eq!((marker.candidates.len(), marker.editors), (2, vec!["s|a".to_string()]));
}

#[test]
fn the_only_writer_since_the_last_pass_is_named_though_the_error_is_in_anothers_file() {
    let (f, tree) = crossing(&[("s|b", "two.rs", 5), ("s|a", "one.rs", 20)]);
    let marker = failed_in(&f, &tree, "two.rs");
    assert_eq!((marker.writer.as_str(), marker.candidates.len()), ("s|a", 0));
}

#[test]
fn a_writer_who_edits_a_crate_already_broken_is_not_added() {
    let (f, tree) = crossing(&[("s|a", "one.rs", 20)]);
    failed_in(&f, &tree, "two.rs");
    edited(&f, &tree, &("s|b", "two.rs", TEST_NOW_MS - 1));
    let marker = failed_in(&f, &tree, "two.rs");
    assert_eq!((marker.writer.as_str(), marker.candidates.len()), ("s|a", 0));
}

#[test]
fn a_pass_nothing_proves_does_not_narrow_who_broke_it() {
    let (f, tree) = crossing(&[("s|a", "one.rs", 20), ("s|b", "two.rs", 30)]);
    let unsure = CheckRecord { writer: "s|c".into(), ts: 25, ok: true, unproven: true, scope: vec![f.temp.path("tree/a")], ..CheckRecord::default() };
    record_check(&f.turns, &tree, &unsure, &f.env);
    assert_eq!(failed_in(&f, &tree, "two.rs").candidates.len(), 2);
}

/// The marker of `output`, whose failing file is `file` of the crate `a`.
fn marked(f: &Fixture, tree: &str, file: &str, output: &str) -> Marker {
    let files = [resolve(Style::native(), &f.temp.path(&format!("tree/a/{file}")), &[])];
    let trees = [tree.to_string()];
    let failure = Failure {
        output,
        files: &files,
        crates: &[],
        scope: &[],
        checker: None,
        trees: &trees,
        tree_of: &|_| tree.to_string(),
        now_ms: TEST_NOW_MS,
    };
    mark_broken(&f.markers, &failure, &Writers { turns: &f.turns, holders: &f.holders, env: &f.env }).remove(0)
}

#[test]
fn a_library_broken_under_a_test_build_is_dated_by_the_last_pass() {
    let (f, tree) = crossing(&[("s|a", "one.rs", 5), ("s|b", "two.rs", 30)]);
    let output = "src/two.rs:1:1: error[E0425]: cannot find value `x`\nerror: could not compile `a` (lib test) due to 1 previous error\nerror: could not compile `a` (lib) due to 1 previous error\n";
    assert_eq!(marked(&f, &tree, "src/two.rs", output).writer, "s|b");
}

#[test]
fn a_pass_does_not_prove_who_broke_a_test_alone() {
    let (f, tree) = crossing(&[("s|b", "two.rs", 30)]);
    f.temp.write("tree/a/tests/live.rs", "t");
    f.turns.append_record(&tree, "toolwrites", &json!({ "w": "s|a", "p": "a/tests/live.rs", "ts": 5, "c": true }));
    let output = "error[E0425]: cannot find value `x`\n --> tests/live.rs:1:1\nerror: could not compile `a` (test \"live\") due to 1 previous error\n";
    let marker = marked(&f, &tree, "tests/live.rs", output);
    assert_eq!((marker.writer.as_str(), marker.candidates), ("", vec!["s|a".to_string(), "s|b".to_string()]));
}

/// A test of `a` takes in a file of the workspace's target folder by its path.
#[test]
fn a_failing_file_outside_every_crate_marks_the_crate_that_failed_and_not_the_whole_workspace() {
    let (f, tree) = crossing(&[("s|b", "one.rs", 30), ("s|old", "one.rs", 5)]);
    f.temp.write("tree/Cargo.toml", "[workspace]\nmembers = [\"a\", \"z\"]\n");
    f.temp.write("tree/target/x.rs", "t");
    for (writer, file) in [("s|a", "target/x.rs"), ("s|z", "z/src/lib.rs")] {
        f.turns.append_record(&tree, "toolwrites", &json!({ "w": writer, "p": file, "ts": 40, "c": true }));
    }
    let native = |rel: &str| resolve(Style::native(), &f.temp.path(rel), &[]);
    let (files, crates, trees) = ([native("tree/target/x.rs")], [native("tree/a")], [tree.clone()]);
    let output = "error[E0616]: field `m` is private\n --> a/tests/../../target/x.rs:1:1\nerror: could not compile `a` (test \"more\") due to 1 previous error\n";
    let failure = Failure { output, files: &files, crates: &crates, scope: &crates, checker: None, trees: &trees, tree_of: &|_| tree.clone(), now_ms: TEST_NOW_MS };
    let marked = mark_broken(&f.markers, &failure, &Writers { turns: &f.turns, holders: &f.holders, env: &f.env });
    assert_eq!(marked.iter().map(|mark| mark.crate_dir.clone()).collect::<Vec<_>>(), crates);
    assert!(marked[0].file.ends_with("target/x.rs") && !marked[0].hash.is_empty());
    assert_eq!((marked[0].candidates.clone(), marked[0].editors.clone()), (vec!["s|a".to_string(), "s|b".to_string()], vec!["s|a".to_string()]));
}

#[test]
fn a_shifted_line_is_the_same_error_in_the_short_format() {
    let (f, tree) = crossing(&[("s|a", "one.rs", 20)]);
    let output = |line: u8| format!("src/two.rs:{line}:1: error[E0425]: cannot find value `x`\nerror: could not compile `a` (lib) due to 1 previous error\n");
    marked(&f, &tree, "src/two.rs", &output(1));
    edited(&f, &tree, &("s|b", "two.rs", TEST_NOW_MS - 1));
    assert_eq!(marked(&f, &tree, "src/two.rs", &output(4)).writer, "s|a");
}

#[test]
fn a_refused_edit_names_the_crates_left_broken() {
    let f = fixture();
    let tree = resolve(Style::native(), &f.temp.path("tree"), &[]);
    f.turns.append_record(&tree, "toolwrites", &json!({ "w": "s|a", "p": "a/src/lib.rs", "ts": TEST_NOW_MS - 1000 }));
    let note = |writer| {
        let query = LeftBroken {
            tree: &tree,
            checks_root: &tree,
            file: "a/src/lib.rs",
            writer,
            not_after: i64::MAX,
            cwd: &tree,
            now_ms: TEST_NOW_MS,
        };
        left_broken_note(&f.markers, &f.turns, &query, &f.env)
    };
    assert!(note("s|a").is_empty(), "with no check recorded nothing is unchecked");
    let record = CheckRecord { writer: "s|b".into(), ts: TEST_NOW_MS - 10, ok: true, scope: Vec::new(), ..CheckRecord::default() };
    record_check(&f.turns, &tree, &record, &f.env);
    let lines = note("s|a");
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("MAY BE LEFT HALF EDITED") && lines[0].contains("(the crate of this edit) has edits of yours no cargo check has covered"), "{}", lines[0]);
    assert!(note("").is_empty() && note("s|c").is_empty());
}

#[test]
fn only_another_writer_claiming_the_file_is_a_culprit() {
    let claimant = |agent: &str| {
        json!({ "session": "s", "agent": agent, "tree": "t", "claims": { "a.rs": 1 } }).as_object().unwrap().clone()
    };
    let claimants = [claimant("a"), claimant("b")];
    let files = ["a.rs".to_string(), "c.rs".to_string()];
    let found = culprits(&files, "s|a", &claimants, &|_, file| file.to_string());
    assert_eq!(found.iter().map(|c| (c.file.as_str(), c.claimant["agent"].as_str())).collect::<Vec<_>>(), [("a.rs", Some("b"))]);
}

#[test]
fn a_package_that_failed_is_found_among_the_scope() {
    let f = fixture();
    let scope = [f.temp.path("tree/a"), "!x".to_string()];
    assert_eq!(package_crates(OUTPUT, &scope, &f.temp.path("")).len(), 1);
    assert!(package_crates("error: could not compile `a`", &scope, &f.temp.path("")).is_empty());
}
