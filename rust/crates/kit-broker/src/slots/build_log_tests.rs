use std::process::Command;

use serde_json::json;

use super::*;
use crate::scratch::Scratch;

const NOW: i64 = 1_700_000_000_000;
const WRITERS: usize = 4;
const THREADS: usize = 4;
const LINES: usize = 100;
/// Long enough that a torn or interleaved write would break a line.
const PADDING: usize = 6000;
const CHILD_ENV: &str = "KIT_BUILD_LOG_CHILD";

fn env_at(state: &str) -> Env {
    Env::from_pairs([("CLAUDE_KIT_REAP_STAMP_DIR", state)])
}

fn record(writer: &str, line: usize) -> Map<String, Value> {
    let Value::Object(map) = json!({ "kind": "edit", "writer": writer, "line": line, "pad": "x".repeat(PADDING) }) else { unreachable!() };
    map
}

fn write_lines(state: &str, writer: &str) {
    std::thread::scope(|scope| {
        for thread in 0..THREADS {
            scope.spawn(move || {
                let env = env_at(state);
                for line in 0..LINES {
                    append(&env, NOW, record(&format!("{writer}-{thread}"), line)).expect("appended");
                }
            });
        }
    });
}

/// One of the processes of `parallel_writers_lose_no_line`; nothing without its variable.
#[test]
fn child_writer() {
    if let Ok(named) = std::env::var(CHILD_ENV) {
        let (writer, state) = named.split_once('|').expect("writer|state");
        write_lines(state, writer);
    }
}

#[test]
fn parallel_writers_lose_no_line() {
    let scratch = Scratch::new("build-log");
    let state = scratch.path("state");
    let this = std::env::current_exe().expect("own program");
    let children: Vec<_> = (0..WRITERS)
        .map(|writer| Command::new(&this).args(["child_writer"]).env(CHILD_ENV, format!("p{writer}|{state}")).stdout(std::process::Stdio::null()).spawn().expect("a writer"))
        .collect();
    for mut child in children {
        assert!(child.wait().expect("ended").success());
    }
    let text = fs::read_to_string(format!("{state}/{LOG_DIR}/2023-11-14.jsonl")).expect("the day's file");
    let lines: std::collections::HashSet<(String, u64)> = text
        .lines()
        .map(|line| {
            let row: Value = serde_json::from_str(line).expect("a whole line");
            (row["writer"].as_str().expect("writer").to_string(), row["line"].as_u64().expect("line"))
        })
        .collect();
    assert_eq!((text.lines().count(), lines.len()), (WRITERS * THREADS * LINES, WRITERS * THREADS * LINES));
}

#[test]
fn a_new_days_file_drops_only_the_days_past_the_kept_ones() {
    let scratch = Scratch::new("build-log-old");
    let state = scratch.path("state");
    let env = env_at(&state);
    let old = scratch.write(&format!("state/{LOG_DIR}/{}.jsonl", day(NOW - (KEPT_DAYS + 1) * MS_PER_DAY)), "{}\n");
    let kept = scratch.write(&format!("state/{LOG_DIR}/{}.jsonl", day(NOW - KEPT_DAYS * MS_PER_DAY)), "{}\n");
    for line in 0..3 {
        append(&env, NOW, record("w", line)).expect("appended");
    }
    assert!(!fs::exists(old).unwrap() && fs::exists(kept).unwrap());
    assert_eq!(fs::read_to_string(format!("{state}/{LOG_DIR}/{}.jsonl", day(NOW))).unwrap().lines().count(), 3);
}
