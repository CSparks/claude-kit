use serde_json::json;

use super::*;
use crate::slots::build_log::build_of;
use crate::slots::tests_support::node;

const SECRET: &str = "hunter2";
const FILTERS: &str = "test -p game --lib token::tests::a_secret_is_kept password_check -- --exact keys::press --test-threads=4 --skip auth";

/// Calls with a secret in them, and how they are shown.
fn calls() -> Vec<(Vec<String>, &'static str)> {
    let github = format!("ghp_{}", "a1".repeat(18));
    let list: [(&[&str], &str); 17] = [
        (&["install", "--token", "SECRET", "x"], "install --token *** x"),
        (&["install", "--token=SECRET", "x"], "install --token=*** x"),
        (&["install", "--pat", "SECRET", "x"], "install --pat *** x"),
        (&["run", "--", "--bearer", "SECRET", "--cookie=SECRET"], "run -- --bearer *** --cookie=***"),
        (&["build", "--config", "registries.mine.token = \"SECRET\""], "build --config registries.mine.token =***"),
        (&["build", "--config=registry={index=\"a\", \"token\"=\"SECRET\"}"], "build --config=registry={index=\"a\", \"token\"=***"),
        (&["run", "--", "--api-key", "SECRET", "API_KEY=SECRET", "apiKey:SECRET", "level=3"], "run -- --api-key *** API_KEY=*** apiKey:*** level=3"),
        (&["run", "--", "Authorization: Bearer SECRET"], "run -- Authorization:***"),
        (&["install", "--git", "https://me:SECRET@host/x"], "install --git https://***@host/x"),
        (&["install", "--git=ssh://SECRET@host/x?access_token=SECRET"], "install --git=ssh://***@host/x?access_token=***"),
        (&["run", "-p", "game", "--", "SECRET", "--seed", "4"], "run -p game -- *** --seed 4"),
        (&["r", "--", "SECRET"], "r -- ***"),
        (&["+nightly", "run", "--", "SECRET"], "+nightly run -- ***"),
        (&["login", "SECRET"], "login ***"),
        (&["test", "GITHUB"], "test ***"),
        (&["run", "--", "--with", "GITHUB", "--value=GITHUB"], "run -- --with *** --value=***"),
        (&["test", "ask-for-something-very-long-indeed"], "test ask-for-something-very-long-indeed"),
    ];
    list.map(|(args, shown)| (args.iter().map(|arg| arg.replace("SECRET", SECRET).replace("GITHUB", &github)).collect(), shown)).into()
}

fn leaks(text: &str) -> bool {
    text.contains(SECRET) || text.contains("a1a1")
}

#[test]
fn every_form_of_a_secret_is_masked() {
    for (at, (args, shown)) in calls().into_iter().enumerate() {
        let text = command_text(&args);
        assert!(!leaks(&text), "call {at} shows its secret");
        assert_eq!(text, format!("cargo {shown}"));
    }
    // Cut after it is masked, so no half of a secret is left at the end.
    let long = "a".repeat(COMMAND_CHARS - "cargo test  --token hun".len());
    assert!(!command_text(&["test", &long, "--token", SECRET].map(str::to_string)).contains("hun"));
}

#[test]
fn the_node_runner_shows_a_call_the_same() {
    let args: Vec<Vec<String>> = calls().into_iter().map(|(args, _)| args).chain([FILTERS.split(' ').map(str::to_string).collect()]).collect();
    let theirs = node("const { shownArgs } = await import('./scripts/broker/build-classify.mjs'); console.log(JSON.stringify(input.map((a) => `cargo ${shownArgs(a)}`)));", &json!(args));
    for (at, args) in args.iter().enumerate() {
        assert!(theirs[at] == command_text(args), "call {at} differs");
    }
}

/// The hold of a runner that wrote its command as it was given, as the log line of an edit names it.
#[test]
fn a_raw_label_of_a_hold_reaches_no_log_line() {
    for (at, (args, _)) in calls().into_iter().enumerate() {
        let label = format!("D:/token: x: cargo {}", args.join(" "));
        let build = build_of(&json!({ "label": label, "cwd": "D:/token: x", "pid": 7 }));
        let text = build["command"].as_str().unwrap();
        assert!(text.starts_with("cargo ") && !leaks(text), "call {at}: {} characters", text.len());
    }
    let build = build_of(&json!({ "label": format!("D:/game: cargo {FILTERS}"), "cwd": "D:/game" }));
    assert_eq!(build["command"], format!("cargo {FILTERS}"));
    assert_eq!(build_of(&json!({}))["command"], serde_json::Value::Null);
}

#[test]
fn a_test_filter_stays_readable_in_the_log() {
    assert_eq!(command_text(&FILTERS.split(' ').map(str::to_string).collect::<Vec<_>>()), format!("cargo {FILTERS}"));
}
