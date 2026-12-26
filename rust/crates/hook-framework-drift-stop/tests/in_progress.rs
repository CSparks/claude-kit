//! A stop is held for framework work nobody has in hand; work of a running agent, or of one that ended on a build not
//! yet over, is listed and holds nothing (KIT-T2330). The port alone: the JavaScript holds all of it.

use hook_framework_drift_stop::CHECK;
use hook_parity::{compare, Report, Side};
use serde_json::{json, Value};

fn path(side: &Side, below: &str) -> String {
    format!("{}/{below}", side.dir.replace('\\', "/"))
}

fn git(side: &Side, args: &[&str]) {
    let mut all = vec!["-C", "../dev/rapid-game", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    all.extend_from_slice(args);
    side.git(&all);
}

fn framework(side: &Side, files: &[String]) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    for file in files {
        side.write(&format!("dev/rapid-game/{file}"), "fn a() {}\n");
    }
    side.git(&["init", "-q", "-b", "main", "../dev/rapid-game"]);
    git(side, &["add", "."]);
    git(side, &["commit", "-q", "-m", "seed"]);
    git(side, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    side.write("registry.json", &json!({ "projects": { "rapid-game": path(side, "dev/rapid-game") }, "excluded": [] }).to_string());
}

fn edit(side: &Side, file: &str) {
    side.write(&format!("dev/rapid-game/{file}"), "fn a() { 2 }\n");
}

fn assistant(content: Value) -> String {
    format!("{}\n", json!({ "type": "assistant", "timestamp": "2026-06-15T09:00:00.000Z", "message": { "content": content } }))
}

fn writes(side: &Side, files: &[String]) -> String {
    files
        .iter()
        .map(|file| {
            let input = json!({ "file_path": path(side, &format!("dev/rapid-game/{file}")), "new_string": "fn a() { 2 }\n" });
            assistant(json!([{ "type": "tool_use", "name": "Edit", "input": input }]))
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum End {
    Running,
    HandedBack,
}

fn agent(side: &Side, id: &str, files: &[String], end: End, report: &str) {
    let mut rows = writes(side, files);
    if end == End::HandedBack {
        rows += &assistant(json!([{ "type": "tool_use", "name": "SubagentHandback", "input": { "message": report } }]));
        rows += &format!("{}\n", json!({ "type": "user", "message": { "content": [{ "type": "tool_result" }] } }));
    }
    side.write(&format!("t/subagents/agent-{id}.jsonl"), &rows);
}

fn stop(prepare: impl Fn(&Side)) -> Report {
    compare(CHECK, prepare, |side| -> Value {
        json!({ "hook_event_name": "Stop", "session_id": "live", "cwd": side.repo, "transcript_path": path(side, "t.jsonl") })
    })
}

fn files(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

/// One agent with `end` edited `src/a.rs`; `more` adds to the scene.
fn one_agent(end: End, report: &str, more: impl Fn(&Side)) -> Report {
    stop(|side| {
        let a = files(&["src/a.rs"]);
        framework(side, &a);
        edit(side, "src/a.rs");
        agent(side, "aaaa1111", &a, end, report);
        side.write("t.jsonl", "");
        more(side);
    })
}

#[test]
fn a_file_the_main_thread_edited_holds_the_stop_and_the_agents_are_listed() {
    let report = stop(|side| {
        let all = files(&["src/a.rs", "src/b.rs"]);
        framework(side, &all);
        edit(side, "src/a.rs");
        edit(side, "src/b.rs");
        side.write("t.jsonl", &writes(side, &all[..1]));
        agent(side, "aaaa1111", &all, End::Running, "");
    });
    assert_eq!(report.rust.status, 2, "{:?}", report.rust);
    assert!(report.rust.stderr.contains("src/a.rs") && report.rust.stderr.contains("in progress by aaaa1111"), "{:?}", report.rust);
}

#[test]
fn an_agent_that_ended_or_was_cut_off_holds_nothing_in_hand() {
    let ended = one_agent(End::HandedBack, "done", |_| {});
    assert_eq!(ended.rust.status, 2, "{:?}", ended.rust);
    let unrecorded = one_agent(End::HandedBack, "Handoff: waiting on run r-none-1", |_| {});
    assert_eq!(unrecorded.rust.status, 2, "{:?}", unrecorded.rust);
    let killed = one_agent(End::Running, "", |side| {
        side.write("repo/.ai/agents.jsonl", &format!("{}\n", json!({ "id": "aaaa1111", "status": "killed", "ts": "2026-06-15T09:00:00.000Z" })));
    });
    assert_eq!(killed.rust.status, 2, "{:?}", killed.rust);
}

#[test]
fn a_commit_with_a_file_no_agent_has_in_hand_holds_the_stop() {
    let report = stop(|side| {
        let all = files(&["src/a.rs", "src/b.rs"]);
        framework(side, &all);
        edit(side, "src/a.rs");
        edit(side, "src/b.rs");
        git(side, &["commit", "-q", "-am", "work"]);
        agent(side, "aaaa1111", &all[..1], End::Running, "");
        side.write("t.jsonl", "");
    });
    assert_eq!(report.rust.status, 2, "{:?}", report.rust);
    assert!(report.rust.stderr.contains("1 local commit not on origin/main"), "{:?}", report.rust);
}

#[test]
fn a_running_agent_s_file_is_listed_and_holds_nothing() {
    let report = one_agent(End::Running, "", |_| {});
    assert_eq!(report.rust.status, 0, "{:?}", report.rust);
}

/// A screenshot a tool returned is one row longer than the tail first read.
#[test]
fn a_running_agent_whose_newest_row_is_a_large_tool_result_still_has_its_file_in_hand() {
    let report = one_agent(End::Running, "", |side| {
        let rows = writes(side, &files(&["src/a.rs"]));
        let picture = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "content": "x".repeat(600 * 1024) }] } });
        side.write("t/subagents/agent-aaaa1111.jsonl", &format!("{rows}{picture}\n"));
    });
    assert_eq!(report.rust.status, 0, "{:?}", report.rust);
}

/// The report names no run: the writer's own detached run on the crate holds the file while it runs, and only then.
#[test]
fn an_ended_agent_s_own_running_run_holds_its_file_without_being_named() {
    let ran = |status: Option<&'static str>| {
        stop(|side| {
            let a = files(&["src/a.rs"]);
            framework(side, &files(&["src/a.rs", "Cargo.toml"]));
            edit(side, "src/a.rs");
            agent(side, "aaaa1111", &a, End::HandedBack, "done");
            side.write("t.jsonl", "");
            if let Some(status) = status {
                let run = json!({ "id": "r-1", "writer": "live|aaaa1111", "status": status, "command": "cargo test -p rapid-game" });
                side.write("repo/target/broker/runs/r-1.json", &run.to_string());
            }
        })
    };
    let running = ran(Some("running"));
    assert_eq!(running.rust.status, 0, "{:?}", running.rust);
    for over in [Some("ended"), None] {
        let report = ran(over);
        assert_eq!(report.rust.status, 2, "{over:?} {:?}", report.rust);
    }
}

#[test]
fn a_named_build_keeps_the_work_in_hand_until_it_ends() {
    let waiting = |finished: &'static str| {
        one_agent(End::HandedBack, "Handoff: the build is run r-abc-1, not over", move |side| {
            side.write("repo/target/broker/runs/r-abc-1.json", &json!({ "id": "r-abc-1" }).to_string());
            side.write("repo/target/broker/finished.log", finished);
        })
    };
    let pending = waiting("");
    assert_eq!(pending.rust.status, 0, "{:?}", pending.rust);
    let over = waiting("2026-06-15T09:00:00.000Z r-abc-1 passed agent=aaaa1111 ticket=-\n");
    assert_eq!(over.rust.status, 2, "{:?}", over.rust);
}

#[test]
fn six_running_agents_with_82_files_and_3_local_commits_are_not_held() {
    let report = stop(|side| {
        let all: Vec<String> = (0..85).map(|at| format!("src/f{at}.rs")).collect();
        framework(side, &all);
        for file in &all[82..] {
            edit(side, file);
            git(side, &["commit", "-q", "-am", "work"]);
        }
        for file in &all[..82] {
            edit(side, file);
        }
        for (at, part) in all.chunks(15).enumerate() {
            agent(side, &format!("agent{at:04}"), part, End::Running, "");
        }
        side.write("t.jsonl", "");
    });
    assert_eq!(report.rust.status, 0, "{:?}", report.rust);
}
