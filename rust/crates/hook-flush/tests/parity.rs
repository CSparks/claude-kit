//! The port against the JavaScript: a landing the anchor does not name, an anchor that is current, a ruling still in
//! the inbox, a dead citation and the reminder before a compaction. Then the cost of an ordinary stop.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_core::testing::TestCall;
use hook_flush::CHECK;
use hook_parity::{compare, Report, Side};
use kit_store::questions::orphan_shells::project_slug;
use serde_json::{json, Value};
use stop_fixture::{assistant, hydrate, jsonl, tool, user};

const CONFIG: &str = "ids:\n  key: \"KIT\"\n";

fn run(event: &str, seed: impl Fn(&Side)) -> Report {
    let report = compare(
        CHECK,
        |side| {
            side.write("t.jsonl", &jsonl(&[user("go"), assistant("Done.")]));
            side.write("repo/.ai/config.yml", CONFIG);
            seed(side);
            hydrate(side, &side.repo);
        },
        |side| json!({ "hook_event_name": event, "session_id": "parity", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) }),
    );
    // What each way keeps on disk may differ; what the agent reads may not.
    // Standard output of a Stop is the web page rider's, which flush does not print.
    let out = if event == "Stop" { String::new() } else { shown(&report.javascript.stdout) };
    assert_eq!((report.rust.status, shown(&report.rust.stdout)), (report.javascript.status, out), "{:?}", report.rust);
    // A blocked stop carries the web page rider's notice after the block, which flush does not print.
    let (ours, theirs) = (shown(&report.rust.stderr), shown(&report.javascript.stderr));
    let theirs = theirs.split("The kit web page server on port").next().unwrap_or_default().to_string();
    if ours != theirs {
        let at = ours.chars().zip(theirs.chars()).take_while(|(a, b)| a == b).count();
        let near = |text: &str| text.chars().skip(at.saturating_sub(60)).take(200).collect::<String>();
        panic!("stderr differs at {at}: rust {:?} javascript {:?}", near(&ours), near(&theirs));
    }
    report
}

/// A text without the fixture folder's name, which differs between the two ways.
fn shown(text: &str) -> String {
    let mut out = text.to_string();
    while let Some(start) = out.find("kit-parity-") {
        let end = out[start..].find(['/', '\\']).map_or(out.len(), |end| start + end);
        out.replace_range(start..end, "SIDE");
    }
    out
}

fn commit(side: &Side, date: &str) {
    side.write("repo/src/a.rs", "fn a() {}\n");
    side.git(&["add", "-A"]);
    let mut env = side.env.clone();
    env.set("GIT_AUTHOR_DATE", date);
    env.set("GIT_COMMITTER_DATE", date);
    let done = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "a counter (KIT-T1)"])
        .current_dir(&side.repo)
        .env_clear()
        .envs(env.iter())
        .status()
        .expect("git");
    assert!(done.success());
}

fn stale_anchor(side: &Side) {
    side.write("repo/.ai/SESSION.md", "state\n");
    let anchor = std::path::Path::new(&side.repo).join(".ai/SESSION.md");
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    std::fs::File::options().write(true).open(anchor).and_then(|file| file.set_modified(old)).expect("an old anchor");
}

#[test]
fn a_turn_that_landed_nothing_says_nothing() {
    let report = run("Stop", |_| {});
    assert_eq!(report.rust.status, 0, "{:?}", report.rust);
}

#[test]
fn a_decision_the_anchor_does_not_name_is_held_as_the_javascript_holds_it() {
    let report = run("Stop", |side| {
        stale_anchor(side);
        side.write("repo/.ai/decisions/KIT-D1-x.md", "---\nid: KIT-D1\nstatus: open\n---\nchosen\n");
    });
    assert_eq!(report.rust.status, 2, "{:?}", report.rust);
    assert!(report.rust.stderr.contains("but a decisions edit landed"), "{:?}", report.rust);
}

#[test]
fn a_commit_is_noted_in_the_anchor_and_holds_nothing_for_itself() {
    let report = run("Stop", |side| {
        stale_anchor(side);
        commit(side, "2026-06-15T09:00:05Z");
    });
    assert_eq!(report.rust.status, 0, "{:?}", report.rust);
}

#[test]
fn a_ruling_captured_this_turn_is_held_as_the_javascript_holds_it() {
    let report = run("Stop", |side| {
        side.write(
            "repo/.ai/inbox/2026-06-15-0900-rule.md",
            "---\nid: KIT-N9\n---\nMaintainer: \"never write a new branch here, I want it on main always\"\n",
        );
    });
    assert_eq!(report.rust.status, 2, "{:?}", report.rust);
}

#[test]
fn a_cited_file_that_is_gone_is_named() {
    let report = run("Stop", |side| side.write("repo/.ai/SESSION.md", "see docs/gone/report.md\n"));
    assert!(report.rust.stderr.contains("docs/gone/report.md"), "{:?}", report.rust);
}

#[test]
fn the_reminder_before_a_compaction_is_the_javascripts() {
    let report = run("PreCompact", |side| {
        commit(side, "2026-06-15T09:00:05Z");
        side.write("repo/.ai/inbox/a.md", "an item\n");
    });
    let printed: Value = Value::String(report.rust.stdout.clone());
    assert!(printed.as_str().is_some_and(|text| text.contains("1 UN-TRIAGED inbox item(s)")), "{printed}");
}

#[test]
fn an_ordinary_stop_and_a_compaction_start_no_program() {
    let side = Side::new("cost");
    let mut rows = vec![user("go"), assistant("The counter now starts at zero.")];
    rows.extend((0..2_000).map(|i| tool(&format!("t{i}"), "Read", json!({ "file_path": "a.rs" }))));
    side.write("t.jsonl", &jsonl(&rows));
    side.write("repo/.ai/config.yml", CONFIG);
    side.write("repo/.ai/SESSION.md", "state\n");
    commit(&side, "2026-06-14T09:00:00Z");
    hydrate(&side, &side.repo);
    let payload = json!({ "hook_event_name": "Stop", "session_id": "cost", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) });
    // A machine asks its core count once and keeps it; the fixture's home is new.
    let call = || side.env.iter().fold(TestCall::new(payload.clone()).cwd(&side.repo), |call, (name, value)| call.env(name, value)).env("CLAUDE_KIT_PHYSICAL_CORES", "8");
    call().assert_within(CHECK, CHECK.budget()).expect("an ordinary stop");
    let compaction = json!({ "hook_event_name": "PreCompact", "session_id": "cost", "cwd": side.repo });
    let compacting = side.env.iter().fold(TestCall::new(compaction).cwd(&side.repo), |call, (name, value)| call.env(name, value)).env("CLAUDE_KIT_PHYSICAL_CORES", "8");
    compacting.assert_within(CHECK, CHECK.budget()).expect("a compaction");

    // Nor with a dead citation in the anchor and a shell that never closed.
    side.write("repo/.ai/SESSION.md", "see docs/gone/report.md\n");
    let project = project_slug(&call().build().root());
    let started = json!({ "message": { "content": [{ "type": "tool_use", "name": "Bash", "id": "u1", "input": { "command": "zz_never_started_program.py", "run_in_background": true } }] } });
    let told = json!({ "message": { "content": [{ "type": "tool_result", "tool_use_id": "u1", "content": "running with ID: bshell1" }] } });
    side.write(&format!("transcripts/{project}/cost.jsonl"), &format!("{started}\n{told}\n"));
    side.write(&format!("tasks/{project}/cost/tasks/bshell1.output"), "running");
    let hour_on = kit_base::Clock::system().now_ms + 3_600_000;
    let base = |name: &str| format!("{}/{name}", side.dir);
    let later = || call().env("CLAUDE_KIT_TRANSCRIPTS_BASE", &base("transcripts")).env("CLAUDE_KIT_TASKS_BASE", &base("tasks")).now_ms(hour_on);
    let first = later().run(CHECK).expect("a stop");
    assert!(first.notes.contains("docs/gone/report.md") && !first.notes.contains("bshell1"), "{first:?}");
    let looked = || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while hook_session_rules::orphan_verify::looking() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    looked();
    // One the transcript does not tell of is looked into beside the stop and named at the next.
    side.write(&format!("tasks/{project}/cost/tasks/bshell2.output"), "running");
    later().assert_within(CHECK, CHECK.budget()).expect("a stop that sees a shell for the first time");
    looked();
    let next = later().run(CHECK).expect("a stop");
    assert!(next.notes.contains("bshell2") && !next.notes.contains("bshell1"), "{next:?}");
    later().assert_within(CHECK, CHECK.budget()).expect("a stop with an old shell and a dead citation");
    looked();

    // A shell that ended since the last look is not named, whatever that look found.
    side.write(&format!("tasks/{project}/cost/tasks/bshell2.output"), "running\n[exited with code 0]\n");
    assert!(!later().run(CHECK).expect("a stop").notes.contains("bshell2"));
    looked();

    // The files of a session's old shells are opened beside the stop, never on its way.
    for at in 0..400 {
        side.write(&format!("tasks/{project}/cost/tasks/bold{at:04}.output"), "[exited with code 0]\n");
    }
    later().assert_within(CHECK, CHECK.budget()).expect("a stop of a session with many old shells");
    looked();

    // A cited file that goes while the anchor stays is named at the next stop.
    side.write("repo/docs/here.md", "x");
    side.write("repo/.ai/SESSION.md", "see docs/here.md\n");
    assert!(!later().run(CHECK).expect("a stop").notes.contains("docs/here.md"));
    std::fs::remove_file(format!("{}/docs/here.md", side.repo)).expect("removed");
    assert!(later().run(CHECK).expect("a stop").notes.contains("docs/here.md"));
}
