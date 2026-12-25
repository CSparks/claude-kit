//! What the tests of the Stop hooks share: transcript rows, the comparison with the JavaScript on one transcript and
//! the cost of an ordinary stop.

#![allow(dead_code)]

use hook_core::testing::TestCall;
use hook_core::Check;
use hook_parity::{compare, Report, Side};
use serde_json::{json, Value};

pub fn user(text: &str) -> Value {
    json!({ "type": "user", "timestamp": "2026-06-15T09:00:00.000Z", "message": { "content": text } })
}

pub fn assistant(text: &str) -> Value {
    json!({ "type": "assistant", "timestamp": "2026-06-15T09:00:01.000Z", "message": { "content": [{ "type": "text", "text": text }] } })
}

pub fn tool(id: &str, name: &str, input: Value) -> Value {
    json!({ "type": "assistant", "timestamp": "2026-06-15T09:00:02.000Z", "message": { "content": [{ "type": "tool_use", "id": id, "name": name, "input": input }] } })
}

pub fn jsonl(rows: &[Value]) -> String {
    rows.iter().map(|row| format!("{row}\n")).collect()
}

/// Builds the fixture's database (`CLAUDE_KIT_DB` of a side) from one store, with the JavaScript hydrate.
pub fn hydrate(side: &Side, root: &str) {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/hydrate-db.mjs");
    let db = format!("{}/kit.sqlite", side.dir);
    let ran = std::process::Command::new("node").arg(script).args(["--root", root, "--db", &db]).output().expect("node");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
}

fn stop(side: &Side, extra: &Value) -> Value {
    let mut payload = json!({ "hook_event_name": "Stop", "session_id": "parity", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) });
    if let (Some(payload), Some(extra)) = (payload.as_object_mut(), extra.as_object()) {
        payload.extend(extra.clone());
    }
    payload
}

/// Runs both hooks on a `Stop` with this transcript in a fixture `seed` prepared, and judges nothing.
pub fn both(check: &dyn Check, rows: &[Value], extra: Value, seed: impl Fn(&Side)) -> Report {
    compare(
        check,
        |side| {
            side.write("t.jsonl", &jsonl(rows));
            seed(side);
        },
        |side| stop(side, &extra),
    )
}

/// Runs both hooks on a `Stop` with this transcript in a fixture `seed` prepared, and fails on any difference.
pub fn agree_in(check: &dyn Check, rows: &[Value], extra: Value, seed: impl Fn(&Side)) -> Report {
    let report = both(check, rows, extra, seed);
    // Two listed differences, both in what is kept on disk: the JavaScript writes the once-only record of a block in the
    // temp folder (`kit_store::frameworks::block_once` uses the private state folder) and caches the kit ticket rows
    // (the port opens only the tickets the session names). Outputs are compared before files, so a first difference in
    // either means the outputs agree.
    if let Err(why) = &report.verdict {
        // The database's own files hold what each way's reading left in them.
        assert!(why.contains("differs: state/block-once/") || why.contains("differs: cache/kit-bugs-") || why.contains("differs: kit.sqlite"), "{why}");
    }
    report
}

pub fn agree(check: &dyn Check, rows: &[Value]) -> Report {
    agree_in(check, rows, json!({}), |_| {})
}

/// The exit status and standard error of a rider and its port on one Stop, each in a fixture of its own. The launcher
/// runs a rider only after its carrier, so the script is run by itself. Fixture folder names read `SIDE`.
pub fn rider(check: &dyn Check, rows: &[Value], extra: Value, seed: impl Fn(&Side)) -> ((i32, String), (i32, String)) {
    let fixture = |way: &str| {
        let side = Side::new(way);
        side.write("t.jsonl", &jsonl(rows));
        seed(&side);
        side
    };
    let plain = |text: &str| {
        let mut out = text.replace("\\\\", "/").replace('\\', "/");
        while let Some(start) = out.find("kit-parity-") {
            let end = out[start..].find('/').map_or(out.len(), |end| start + end);
            out.replace_range(start..end, "SIDE");
        }
        out
    };
    let theirs = fixture("js");
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../../hooks/{}.mjs", check.name()));
    let mut child = std::process::Command::new("node")
        .arg(script)
        .current_dir(&theirs.repo)
        .env_clear()
        .envs(theirs.env.iter())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    std::io::Write::write_all(&mut child.stdin.take().expect("stdin"), stop(&theirs, &extra).to_string().as_bytes()).expect("payload");
    let done = child.wait_with_output().expect("hook");
    let javascript = (done.status.code().unwrap_or(-1), plain(&String::from_utf8_lossy(&done.stderr)));

    let ours = fixture("rs");
    let call = ours.env.iter().fold(TestCall::new(stop(&ours, &extra)).cwd(&ours.repo), |call, (name, value)| call.env(name, value));
    let answer = call.run(check).expect("a verdict");
    let status = if answer.is_refusal() { 2 } else { 0 };
    let said = format!("{}{}", answer.notes, answer.refusal.unwrap_or_default());
    (javascript, (status, plain(&said)))
}

/// The hook's budget on a turn it has nothing to say about, in an adopted repo, a transcript of 2,000 rows behind it.
pub fn costs_little(check: &dyn Check) {
    let side = Side::new("cost");
    let mut rows = vec![user("go"), assistant("The counter now starts at zero.")];
    rows.extend((0..2_000).map(|i| tool(&format!("t{i}"), "Read", json!({ "file_path": "a.rs" }))));
    rows.push(assistant("Done."));
    side.write("t.jsonl", &jsonl(&rows));
    let mut call = TestCall::new(stop(&side, &json!({}))).cwd(&side.repo);
    for (name, value) in side.env.iter() {
        call = call.env(name, value);
    }
    call.assert_within(check, check.budget()).expect("an ordinary stop");
}
