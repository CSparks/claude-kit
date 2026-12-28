use serde_json::json;

use super::*;
use crate::slots::build_log::build_of;
use crate::slots::tests_support::{node, strings};

const SECRET: &str = "hunter2";
const FILTERS: &str = "test -p game --lib token::tests::a_secret_is_kept password_check -- --exact keys::press --test-threads=4 --skip auth";

/// The arguments of a call, the subcommand of cargo it names (none for a project's alias), and how both runners show it.
type Call = (&'static [&'static str], &'static str, &'static str);

const CALLS: &[Call] = &[
    // A secret by the name of its flag or key, or by its form.
    (&["install", "--token", "SECRET", "x"], "install", "install --token *** x"),
    (&["install", "--token=SECRET", "x"], "install", "install --token=*** x"),
    (&["install", "--pat", "SECRET", "x"], "install", "install --pat *** x"),
    (&["build", "--config", "registries.mine.token = \"SECRET\""], "build", "build --config registries.mine.token =***"),
    (&["build", "--config=registry={index=\"a\", \"token\"=\"SECRET\"}"], "build", "build --config=registry={index=\"a\", \"token\"=***"),
    (&["install", "--git", "https://me:SECRET@host/x"], "install", "install --git https://***@host/x"),
    (&["install", "--git=ssh://SECRET@host/x?access_token=SECRET"], "install", "install --git=ssh://***@host/x?access_token=***"),
    (&["test", "GITHUB"], "test", "test ***"),
    // A test filter stays readable, a secret among the filters does not.
    (&["test", "ask-for-something-very-long-indeed"], "test", "test ask-for-something-very-long-indeed"),
    (&["test", "--", "--bearer", "SECRET", "--cookie=SECRET", "keys::press"], "test", "test -- --bearer *** --cookie=*** keys::press"),
    (&["test", "--", "--api-key", "SECRET", "API_KEY=SECRET", "apiKey:SECRET", "level=3"], "test", "test -- --api-key *** API_KEY=*** apiKey:*** level=3"),
    (&["t", "--", "Authorization: Bearer SECRET", "https://SECRET@host"], "test", "t -- Authorization:*** https://***@host"),
    (&["bench", "--", "aims"], "bench", "bench -- aims"),
    (&["nextest", "run", "aims", "--", "--exact"], "nextest", "nextest run aims -- --exact"),
    (&["nextest", "run", "--", "aims"], "cargo-nextest", "nextest run -- aims"),
    // What a program is given is a count.
    (&["run", "--", "SECRET", "--seed", "4"], "run", "run -- <3 words>"),
    (&["run", "--"], "run", "run --"),
    (&["run", "SECRET"], "run", "run <1 words>"),
    (&["run", "SECRET", "--", "SECRET"], "run", "run <3 words>"),
    (&["run", "-p", "game", "--release", "--bin=x", "-j4", "SECRET", "--seed", "4"], "run", "run -p game --release --bin=x -j4 <3 words>"),
    (&["run", "--unknown", "SECRET"], "run", "run <2 words>"),
    (&["run", "--unknown=SECRET"], "run", "run <1 words>"),
    (&["run", "--release=SECRET"], "run", "run <1 words>"),
    (&["run", "--bin", "--", "SECRET"], "run", "run --bin -- <1 words>"),
    (&["build", "--", "SECRET"], "build", "build -- <1 words>"),
    (&["clippy", "-p", "game", "--", "-D", "warnings"], "clippy", "clippy -p game -- <2 words>"),
    (&["rustc", "--", "SECRET"], "rustc", "rustc -- <1 words>"),
    (&["ndk", "-t", "arm64-v8a", "build", "--", "SECRET"], "cargo-ndk", "ndk -t arm64-v8a build -- <1 words>"),
    // Global options before the subcommand.
    (&["--config", "x", "run", "--", "SECRET"], "run", "--config x run -- <1 words>"),
    (&["-Z", "x", "run", "SECRET"], "run", "-Z x run <1 words>"),
    (&["-C", "x", "run", "SECRET"], "run", "-C x run <1 words>"),
    (&["--color", "never", "run", "SECRET"], "run", "--color never run <1 words>"),
    (&["--manifest-path", "x", "run", "SECRET"], "run", "--manifest-path x run <1 words>"),
    (&["+nightly", "--locked", "-v", "--color=never", "run", "SECRET"], "run", "+nightly --locked -v --color=never run <1 words>"),
    (&["r", "SECRET"], "run", "r <1 words>"),
    // A project's alias may hold any argument, `--` too, so all behind it is a count: `run -p xtask --`, `test -- --exact`, and one
    // that takes the short name of a subcommand.
    (&["xtask", "-p", "SECRET"], "", "xtask <2 words>"),
    (&["unit", "keys::press"], "", "unit <1 words>"),
    (&["r", "-p", "SECRET"], "", "r <2 words>"),
    (&["--config", "x", "xtask", "--", "SECRET"], "", "--config x xtask <2 words>"),
    (&["xtask"], "", "xtask"),
    // A subcommand the rule does not know, and none that can be told.
    (&["login", "SECRET"], "login", "login <1 words>"),
    (&["-v", "mystery", "SECRET", "--", "SECRET"], "mystery", "-v mystery <3 words>"),
    (&["--unknown", "SECRET", "run"], "SECRET", ""),
    (&["--version"], "", ""),
];

/// The arguments of a call and the subcommand it names, with a made-up secret.
fn filled((args, sub, _): &Call) -> (Vec<String>, String) {
    // Put together here, so no file holds what looks like a token.
    let github = format!("ghp_{}", "a1".repeat(18));
    let fill = |word: &str| word.replace("SECRET", SECRET).replace("GITHUB", &github);
    (args.iter().map(|arg| fill(arg)).collect(), fill(sub))
}

fn filters() -> Vec<String> {
    strings(&FILTERS.split(' ').collect::<Vec<_>>())
}

fn leaks(text: &str) -> bool {
    text.contains(SECRET) || text.contains("a1a1")
}

#[test]
fn every_call_is_shown_without_its_secret() {
    for (at, call) in CALLS.iter().enumerate() {
        let (args, sub) = filled(call);
        let text = command_text(&args, &sub);
        assert!(!leaks(&text), "call {at} shows its secret");
        assert_eq!(text, format!("cargo {}", call.2).trim_end(), "call {at}");
    }
    // Cut after it is masked, so no half of a secret is left at the end.
    let long = "a".repeat(COMMAND_CHARS - "cargo test  --token hun".len());
    assert!(!command_text(&strings(&["test", &long, "--token", SECRET]), "test").contains("hun"));
}

#[test]
fn the_node_runner_shows_every_call_the_same() {
    let calls: Vec<_> = CALLS.iter().map(filled).chain([(filters(), "test".to_string())]).collect();
    let script = "const { shownArgs } = await import('./scripts/broker/build-classify.mjs');
console.log(JSON.stringify(input.map(([args, sub]) => `cargo ${shownArgs(args, sub)}`.trimEnd())));";
    let theirs = node(script, &json!(calls));
    for (at, (args, sub)) in calls.iter().enumerate() {
        assert!(theirs[at] == command_text(args, sub), "call {at} differs");
    }
}

/// The hold of a runner that wrote its command as it was given, as the log line of an edit names it.
#[test]
fn a_raw_label_of_a_hold_reaches_no_log_line() {
    let of = |label: &str| build_of(&json!({ "label": label, "cwd": "D:/token: x", "pid": 7 }))["command"].as_str().unwrap().to_string();
    for (at, call) in CALLS.iter().enumerate() {
        let tool = if call.1.starts_with("cargo-") { call.1 } else { "cargo" };
        let text = of(&format!("D:/token: x: {tool} {}", filled(call).0.join(" ")));
        assert!(text.starts_with(tool) && !leaks(&text), "call {at}: {} characters", text.len());
        assert_eq!(of(&text), text, "call {at}: shown once more it stays as it is");
    }
    assert_eq!(of(&format!("D:/token: x: cargo {FILTERS}")), format!("cargo {FILTERS}"));
    assert_eq!(of(&format!("other-tool {SECRET}")), "other-tool");
    assert_eq!(build_of(&json!({}))["command"], serde_json::Value::Null);
}

#[test]
fn a_test_filter_stays_readable_in_the_log() {
    assert_eq!(command_text(&filters(), "test"), format!("cargo {FILTERS}"));
}
