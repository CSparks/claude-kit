//! What the build log says of a build, and that a log nobody can write changes nothing else.
#![cfg(windows)]

mod support;

use std::process::Stdio;

use serde_json::{json, Value};
use support::{until, Fixture};

fn of<'a>(lines: &'a [Value], writer: &str, event: &str) -> &'a Value {
    let found: Vec<&Value> = lines.iter().filter(|line| line["writer"] == writer && line["event"] == event).collect();
    assert_eq!(found.len(), 1, "one {event} line of {writer}: {lines:?}");
    found[0]
}

#[test]
fn each_build_of_a_round_has_a_start_and_an_end_line() {
    let at = Fixture::new("log", 4);
    let game = at.game();
    let blocker = at.hold("other", 1, &at.path("game/target"));
    let asks = |writer: &str, filter: &str| {
        let queued = at.tickets().len();
        let mut run = at.rust(&game, &["test", "--lib", filter]);
        run.env("CLAUDE_KIT_BUILD_WRITER", writer).env("CARGO_REGISTRY_TOKEN", "secret").stderr(Stdio::null()).stdout(Stdio::null());
        let child = run.spawn().unwrap();
        until("the build queues", || at.tickets().len() > queued);
        child
    };
    let (mut first, mut second) = (asks("s|a", "one"), asks("s|b", "none"));
    std::fs::remove_file(blocker).unwrap();
    assert!(first.wait().unwrap().success() && second.wait().unwrap().success());
    let lines = at.log();
    assert_eq!(lines.len(), 4);
    let (start, leader, member) = (of(&lines, "s|a", "start"), of(&lines, "s|a", "end"), of(&lines, "s|b", "end"));
    assert_eq!((&start["id"], &start["runner"], &start["command"]), (&leader["id"], &json!("rust"), &json!("cargo test --lib one")));
    assert_eq!(leader["hold"], format!("slot-{}", leader["id"].as_str().unwrap()));
    assert_eq!((&leader["result"], &leader["exit"], &leader["crates_recompiled"]), (&json!("ok"), &json!(0), &json!(["game"])));
    assert_eq!((&leader["round"]["leads"], &member["round"]["id"], &member["round"]["members"]), (&json!(true), &leader["id"], &json!(2)));
    assert_eq!((&member["compiled_again"], &member["crates_recompiled"]), (&json!(false), &json!([])));
    assert!(member["wait_by"]["folder"].as_i64().unwrap() > 0 && member["programs_started_waiting"] == 0, "{member}");
    assert!(leader["programs_started"].as_i64().unwrap() >= 1, "{leader}");
    // The last to pass the sources opened them.
    assert!(leader.get("doors_opened").is_none() && member["closed_ms"].as_i64().unwrap() > 0, "{leader} {member}");
    assert!(!lines.iter().any(|line| line.to_string().contains("secret")));
}

#[test]
fn a_failed_compile_and_a_failed_test_are_told_apart() {
    let at = Fixture::new("log-fails", 4);
    let game = at.game();
    let run = |args: &[&str]| at.rust(&game, args).output().unwrap().status.code().unwrap();
    assert_eq!(run(&["test", "--lib", "--", "--include-ignored"]), 101);
    at.write("game/src/lib.rs", "pub fn one() -> u32 {\n    \"one\"\n}\n");
    assert_eq!(run(&["test", "--lib"]), 101);
    let ends: Vec<Value> = at.log().into_iter().filter(|line| line["event"] == "end").collect();
    assert_eq!((&ends[0]["failed_in"], ends[0].get("error")), (&json!("run"), None));
    assert_eq!((&ends[1]["failed_in"], &ends[1]["error"]), (&json!("compile"), &json!("error[E0308]: mismatched types")));
}

const SECRET: &str = "hunter2";

/// The text of every record in the slot folder.
fn records(at: &Fixture) -> String {
    let texts = |rel: &str| at.names_in(rel).into_iter().map(|name| std::fs::read(at.path(&format!("{rel}/{name}"))).unwrap_or_default()).collect::<Vec<_>>();
    [texts("slots"), texts("slots/queue")].concat().iter().map(|bytes| String::from_utf8_lossy(bytes).into_owned()).collect()
}

#[test]
fn a_secret_in_a_command_never_reaches_the_log_or_a_hold_record() {
    let at = Fixture::new("log-secret", 4);
    let game = at.game();
    let blocker = at.hold("other", 1, &at.path("game/target"));
    let (config, url, value) = (format!("registries.mine.token=\"{SECRET}\""), format!("https://me:{SECRET}@host/x"), format!("API_KEY={SECRET}"));
    let calls: [&[&str]; 3] =
        [&["test", "--lib", "--config", &config], &["test", "--lib", "one", "--", "--skip", &value], &["test", "--lib", "one", "--", "--skip", &url, "--skip", "keys::press"]];
    let mut runs: Vec<_> = calls
        .iter()
        .enumerate()
        .map(|(n, args)| {
            let run = at.rust(&game, args).stderr(Stdio::null()).stdout(Stdio::null()).spawn().unwrap();
            until("the build queues", || at.tickets().len() > n);
            run
        })
        .collect();
    let mut kept = records(&at);
    std::fs::remove_file(blocker).unwrap();
    until("the builds end", || {
        kept.push_str(&records(&at));
        runs.iter_mut().all(|run| run.try_wait().unwrap().is_some())
    });
    at.rust(&game, &["clean", "--dry-run", "--token", SECRET]).output().unwrap();
    let log = at.log();
    let commands: Vec<&str> = log.iter().filter(|line| line["event"] != "end").map(|line| line["command"].as_str().unwrap()).collect();
    assert!(!kept.contains(SECRET), "a ticket or hold record holds a secret");
    assert!(!log.iter().any(|line| line.to_string().contains(SECRET)), "the log holds a secret");
    let expected = [
        "cargo test --lib --config registries.mine.token=***",
        "cargo test --lib one -- --skip API_KEY=***",
        "cargo test --lib one -- --skip https://***@host/x --skip keys::press",
        "cargo clean --dry-run --token ***",
    ];
    assert_eq!(commands, expected);
    assert!(kept.contains("\"round\":") && kept.contains("--skip keys::press"), "the records were read");
}

#[test]
fn a_quiet_run_logs_no_output_of_the_program() {
    let at = Fixture::new("log-quiet", 4);
    let game = at.game();
    at.write("game/src/main.rs", &format!("fn main() {{\n    eprintln!(\"   Compiling {SECRET} v1.0.0\\nerror: {SECRET}\");\n    std::process::exit(7);\n}}\n"));
    at.write("game/.cargo/config.toml", "[alias]\nplay = \"run -q\"\n");
    let calls: [(&[&str], &str); 4] = [(&["run", "-q"], ""), (&["run", "--release"], "true"), (&["play"], ""), (&["run", "--release"], "")];
    for (args, quiet) in calls {
        assert_eq!(at.rust(&game, args).env("CARGO_TERM_QUIET", if quiet.is_empty() { "false" } else { quiet }).output().unwrap().status.code(), Some(7));
    }
    let log = at.log();
    assert!(!log.iter().any(|line| line.to_string().contains(SECRET)), "the log holds what the program printed");
    let ends: Vec<&Value> = log.iter().filter(|line| line["event"] == "end").collect();
    for quiet in &ends[..3] {
        assert!(["error", "crates_recompiled", "failed_in", "compile_end"].iter().all(|field| quiet.get(field).is_none()), "what a quiet run cannot tell is left out");
    }
    assert_eq!((&ends[3]["failed_in"], &ends[3]["crates_recompiled"]), (&json!("run"), &json!([])));
}

#[test]
fn a_log_that_cannot_be_written_leaves_the_build_as_it_was() {
    let at = Fixture::new("log-refused", 4);
    let game = at.game();
    // A file stands where the folder of the logs has to be.
    let blocked = at.write("no-folder", "");
    for (args, code) in [(["test", "--lib"], 0), (["run", "-q"], 7)] {
        let ran = at.rust(&game, &args).env("CLAUDE_KIT_REAP_STAMP_DIR", &blocked).output().unwrap();
        let said = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert_eq!(ran.status.code(), Some(code), "{said}");
        assert_eq!(said.matches("[build-log] this build is not in the build log, and goes on").count(), 1, "{said}");
    }
}
