//! The orient lines against the JavaScript's on one fixture broker folder holding every part they read.

use std::path::Path;
use std::process::Command;

use kit_base::Env;
use serde_json::{json, Value};

use super::*;
use crate::scratch::Scratch;
use crate::slots::iso_time::iso_string;

fn base36(mut n: i64) -> String {
    let mut digits = Vec::new();
    while n > 0 {
        digits.push(std::char::from_digit((n % 36) as u32, 36).expect("digit"));
        n /= 36;
    }
    digits.iter().rev().collect()
}

fn javascript(function: &str, root: &str, now: i64) -> Vec<String> {
    let module = jspath::slashed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/broker/summary.mjs").to_string_lossy());
    let script = "const [, url, fn, root, now] = process.argv.slice(1); const { pathToFileURL } = await import('node:url'); \
        const js = await import(pathToFileURL(url)); console.log(JSON.stringify(js[fn](root, Number(now))));";
    let done = Command::new("node")
        .args(["--input-type=module", "-e", script, "list", &module, function, root, &now.to_string()])
        .output()
        .expect("node");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    serde_json::from_slice(&done.stdout).expect("json")
}

#[test]
fn a_lane_name_that_is_not_a_plain_word_reaches_no_command() {
    let scratch = Scratch::new("lane-name");
    let root = jspath::realpath(&scratch.root()).expect("real root");
    let env = Env::from_process();
    scratch.write(".ai/config.yml", "broker:\n  repos:\n    - name: app\n      path: .\n    - name: \"x;calc\"\n      path: a\n      submodule: true\n    - name: fw-2.a_b\n      path: b\n      submodule: true\n");
    for lane in ["x;calc", "fw-2.a_b"] {
        scratch.write(&format!("target/broker/lanes/{lane}/queue/j-1-a.json"), r#"{"id":"j-1-a"}"#);
    }
    let block = no_daemon_block(&root, &root, 100, &env).expect("block").join("\n");
    assert!(!block.contains("x;calc"), "{block}");
    assert!(block.contains("not safe to paste"), "{block}");
    assert!(block.contains(" --lane fw-2.a_b --log auto"), "{block}");
}

#[test]
fn only_a_path_of_plain_characters_is_put_into_a_command() {
    for path in ["C:/Users/Chris Sparks/dev/claude-kit", r"D:\a (x86)\b_c-d.e", "/home/josé/kit"] {
        assert!(quotable(path), "{path}");
        assert!(start_line(path, path, None).contains(&format!("--root \"{path}\"")), "{path}");
    }
    for path in ["/tmp/$(x)", "a\"b", "a`b", "a'b", "a&b", "a;b", "a|b", "%TEMP%", "a!b", "a\u{201c}b", "a\nb", "C:/PROGRA~1"] {
        assert!(!quotable(path), "{path}");
        let said = start_line("C:/kit/broker.mjs", path, None);
        assert!(!said.contains("node ") && !said.contains(path) && said.contains("the path of this checkout"), "{said}");
        assert!(start_line(path, "C:/r", None).contains("the kit's broker script"), "{path}");
    }
}

#[test]
fn a_look_changes_no_file_but_its_own_stamp() {
    let scratch = Scratch::new("stamp");
    let victim = scratch.write("victim.txt", "keep me");
    let seen = scratch.path("seen");
    std::fs::hard_link(&victim, &seen).expect("link");
    stamp(&seen, 1_700_000_000_000);
    assert_eq!(std::fs::read_to_string(&victim).expect("victim"), "keep me");
    let fresh = scratch.path("fresh");
    stamp(&fresh, 1_700_000_000_000);
    assert_eq!(modified_ms(&fresh), Some(1_700_000_000_000.0));
    let folder = scratch.path("folder");
    std::fs::create_dir(&folder).expect("folder");
    let before = modified_ms(&folder);
    stamp(&folder, 1_700_000_000_000);
    assert_eq!(modified_ms(&folder), before);
}

#[test]
fn both_blocks_read_as_the_javascripts() {
    let scratch = Scratch::new("summary");
    let root = jspath::realpath(&scratch.root()).expect("real root");
    let env = Env::from_process();
    assert_eq!(broker_lines(&root, 0, &env), Ok(Vec::new()));
    let now = kit_base::clock::Clock::system().now_ms;
    let id = |ago: i64, name: &str| format!("j-{}-{name}", base36(now - ago));
    let done = |ago: i64, name: &str, status: &str, commands: Value| {
        let job = id(ago, name);
        // Each job waits 20 s: the green one meets its target only if its compile time is taken for its own run time.
        let record = json!({ "id": job, "status": status, "startedAt": iso_string(now - ago + 20_000),"finishedAt": iso_string(now + 60_000),
            "ticket": "X-T1", "landed": { "sha": "0123456789abcdef" }, "commands": commands, "timings": [{ "phase": "commit", "ms": 900 }] });
        scratch.write(&format!("target/broker/results/{job}.json"), &record.to_string());
    };
    scratch.write("target/broker/logs/log.txt", "Finished `dev` profile in 1m 2.5s\n");
    // Spelled from the real root, as the broker writes it.
    let log = jspath::join(Style::native(), &[&root, "target", "broker", "logs", "log.txt"]);
    done(90_000, "a", "landed", json!([{ "cmd": "cargo test", "durationMs": 70_000, "log": log }]));
    done(20_000, "b", "failed", json!([{ "cmd": "cargo check", "durationMs": 3_000 }]));
    scratch.write(&format!("target/broker/queue/{}.json", id(600_000, "q")), &json!({ "id": id(600_000, "q") }).to_string());
    scratch.write("target/broker/inflight.json", &json!({ "id": "j-9", "startedAt": iso_string(now - 180_000) }).to_string());
    scratch.write("target/broker/live-patched.json", &json!({ "id": "j-9", "why": "landing", "since": iso_string(now) }).to_string());
    let long = "word  ".repeat(40);
    let entries: Vec<Value> = (0..6).map(|i| json!({ "test": format!("t{i}"), "repo": "app", "reason": long, "job": "j-1", "dirty": [] })).collect();
    scratch.write("target/broker/deferred.json", &Value::Array(entries).to_string());

    let ours_block = no_daemon_block(&root, &jspath::join(Style::native(), &[env!("CARGO_MANIFEST_DIR"), "..", "..", ".."]), now, &env).expect("block");
    assert_eq!(ours_block.len(), 3);
    // The JavaScript's line with the two paths unquoted.
    let unquoted: Vec<String> = ours_block.iter().map(|l| l.replace('"', "")).collect();
    assert_eq!(unquoted, javascript("noDaemonBlock", &root, now));
    assert!(ours_block[1].contains("node \"") && ours_block[1].contains("--root \""), "{ours_block:?}");

    // Each side stamps its look, so the stamp is removed between the two.
    let theirs = javascript("brokerLines", &root, now);
    std::fs::remove_file(scratch.path("target/broker/last-seen")).expect("stamp");
    let ours = broker_lines(&root, now, &env).expect("lines");
    assert_eq!(ours, theirs);
    assert!(ours.iter().any(|l| l.starts_with("  landed 01234567 X-T1")), "{ours:?}");
    assert!(ours.iter().any(|l| l.starts_with("  broker 24h: 2 jobs (1 green)") && l.contains("ST-T904 0% of greens")), "{ours:?}");
    // A look stamped after the results were written and finished leaves nothing new for the next one.
    broker_lines(&root, now + 120_000, &env).expect("later look");
    assert!(!broker_lines(&root, now + 130_000, &env).expect("again").iter().any(|l| l.starts_with("  landed")));
}
