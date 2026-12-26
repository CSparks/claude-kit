//! A test filter that matches nearly every name is refused as a whole suite (KIT-T2381). The port alone.

use hook_build_wrap::{broad_filter, CHECK};
use hook_core::testing::{TempDir, TestCall};
use serde_json::json;

#[test]
fn each_form_of_a_near_empty_filter_is_a_whole_suite() {
    for command in [
        "cargo test -p x --lib _",
        "cargo test -p x \"\"",
        "cargo test -p x ''",
        "cargo t -p x a",
        "cargo test -p x --lib -- _",
        "cargo test -p x -- --nocapture e",
        "CARGO_BUILD_JOBS=4 timeout 165 cargo test -j 4 -p x _ 2>&1 | grep result",
        "cd rust && cargo +nightly test --workspace _",
        "builds --run \"cargo test -p x --lib _\" --out target/t.txt",
    ] {
        assert!(broad_filter(command, "bash").is_some(), "{command}");
    }
}

#[test]
fn a_named_filter_a_named_test_file_and_other_cargo_calls_pass() {
    for command in [
        "cargo test -p game --lib racing",
        "cargo test -p game -- held_steer",
        "cargo test -j 4 -p game -- --test-threads 1 held_steer",
        "cargo test -p game --test controls",
        "cargo test -p game --test controls _",
        "cargo test -p game racing > a",
        "cargo build -p x",
        "echo cargo test _",
    ] {
        assert_eq!(broad_filter(command, "bash"), None, "{command}");
    }
}

#[test]
fn library_tests_with_no_name_and_a_run_filtered_only_by_skip_are_a_whole_suite() {
    for command in [
        "cargo test -p x",
        "cargo test",
        "cargo test -p x -- --nocapture",
        "cargo test -p x --tests",
        "cargo test -p x 2>&1 | grep result",
        "cargo test -p x --lib",
        "cargo test -p x --lib -- --nocapture",
        "cargo test -j 4 -p x --lib -- --test-threads 4 --skip layout",
        "cargo test -p x --lib -- --skip layout",
        "cargo test -p x -- --skip layout",
        "cargo test -p x -- --skip=layout",
        "cargo test -p x --lib --test controls",
        "cargo test -p x --lib --message-format short 2>&1 | grep result",
        "builds --run \"cargo test -p x --lib\" --out target/t.txt",
    ] {
        assert!(broad_filter(command, "bash").is_some(), "{command}");
    }
}

#[test]
fn a_name_beside_the_skip_a_compile_and_an_approved_run_pass() {
    for command in [
        "cargo test -p x --lib -- --skip slow racing",
        "cargo test -p x --test controls -- --skip slow",
        "cargo test -p x --lib --no-run",
        "cargo test -p x --lib -- --list",
        "cargo test --help",
        "cargo test -p x # [tests: periodic batch]",
        "cargo test -p x --lib # [tests-signoff: run the whole library]",
        "cargo test -p x --lib # [tests: periodic batch]",
    ] {
        assert_eq!(broad_filter(command, "bash"), None, "{command}");
    }
    assert!(broad_filter("cargo test -p x --lib # [tests-signoff: ]", "bash").is_some(), "no words, no approval");
    assert!(broad_filter("cargo test -p x _ # [tests: periodic batch]", "bash").is_some(), "a near-empty filter stays refused");
}

#[test]
fn the_check_refuses_it_in_the_foreground_and_the_background() {
    let temp = TempDir::new("broad-filter");
    temp.write("repo/.ai/config.yml", "");
    for background in [false, true] {
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "s", "cwd": temp.path("repo"),
            "tool_input": { "command": "cargo test -p x --lib _", "run_in_background": background } });
        let answer = TestCall::new(payload).cwd(&temp.path("repo")).run(CHECK).expect("the check runs");
        assert!(answer.refusal.is_some_and(|why| why.contains("whole suite")), "{background}");
    }
}
