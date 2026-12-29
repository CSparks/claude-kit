//! Progress lines, resumes, orphan shells, earlier work and other live sessions.

use hook_session_rules::live_sessions::{liveness, recent_commits};
use hook_session_rules::orphan_verify::{finished_tasks, foreground_returns, verify_orphans, OsProcess, Verify};
use hook_session_rules::prior_work::{format_age, prior_work, prior_work_lines, Query};
use hook_session_rules::progress_store::*;
use hook_session_rules::reopened::{record_reopen, reopen_state, resume_covers, Reopen};
use kit_broker::slots::iso_time::iso_string;
use kit_store::questions::orphan_shells::Orphan;
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

use crate::support::{env_in, git, node, repo, TempDir};

const HOUR_MS: i64 = 3_600_000;

fn now() -> i64 {
    kit_base::Clock::system().now_ms
}

#[test]
fn a_build_line_starts_ends_is_swept_and_goes_stale() {
    let dir = TempDir::new("progress");
    let root = dir.path("repo");
    let t = now();
    let iso = iso_string(t - 6 * 60_000);
    let long = format!("cargo test   -p x\n{}", "y".repeat(200));
    start_progress(&root, "a1", &long, "", "", &iso);
    start_progress(&root, "a2", "cargo +nightly build", "", "/other", &iso);
    start_progress(&root, "a3", "cargo check", "", "", &iso_string(t - 3 * HOUR_MS));
    start_progress(&root, "a4", "ls", "", "", &iso);
    start_progress(&root, "a5", "cargo clippy", "", "", &iso);
    end_progress(&root, "a2", "cargo +nightly build", "", &iso);
    sweep_progress(&root, "a5", t, &iso);
    let rows = read_progress(&root, t);
    assert_eq!(rows.len(), 1);
    assert_eq!(format_progress(&rows[0], t), "cargo test (6m)");
    assert!(progress_for(&rows, "a1").is_some() && progress_for(&rows, "a2").is_none() && progress_for(&rows, "").is_none());

    let env = env_in(&dir);
    let body = "const m = await lib('hooks/legacy/progress-store.mjs'); const rows = m.readProgress(input.root, input.now); \
                return [rows, rows.map((r) => m.formatProgress(r, input.now)), input.commands.map(m.matchLongRunning), input.payloads.map(m.progressKey)];";
    let commands = ["cargo test", "  cargo   +1.80 check --all", "cd x && cargo test", "cargo testing", "cargo\u{a0}build", "npm test", ""];
    let payloads = [
        json!({ "agent_id": " a9 " }),
        json!({ "agent_id": "", "taskId": "t1" }),
        json!({ "transcript_path": "/p/s/subagents/Agent-ab12.JSONL", "session_id": "s" }),
        json!({ "transcript_path": "/p/s.jsonl", "sessionId": "s2" }),
        json!({}),
    ];
    let theirs = node(&dir, &env, body, &json!({ "root": root, "now": t, "commands": commands, "payloads": payloads }));
    let ours = json!([
        rows,
        rows.iter().map(|r| format_progress(r, t)).collect::<Vec<_>>(),
        commands.map(match_long_running),
        payloads.iter().map(progress_key).collect::<Vec<_>>(),
    ]);
    assert_eq!(ours, theirs);
}

#[test]
fn a_recorded_resume_covers_the_handoffs_it_saw_and_goes_silent() {
    let dir = TempDir::new("reopened");
    let root = dir.path("repo");
    let t = now();
    let tickets = vec!["KIT-T901".to_string()];
    record_reopen(&root, "a1", &tickets, &[("KIT-T901".to_string(), 2)], &iso_string(t - 60_000));
    record_reopen(&root, "a2", &tickets, &[], &iso_string(t - HOUR_MS));
    record_reopen(&root, "", &tickets, &[], &iso_string(t));
    let row = |id: &str| json!({ "id": id }).as_object().cloned().expect("object");
    assert!(resume_covers(&root, &row("a1"), "KIT-T901", 2) && !resume_covers(&root, &row("a1"), "KIT-T901", 3));
    assert_eq!(reopen_state(&root, &row("a1"), "KIT-T901", t, ""), Some(Reopen::Active));
    assert_eq!(reopen_state(&root, &row("a2"), "KIT-T901", t, ""), Some(Reopen::Silent));
    assert_eq!(reopen_state(&root, &row("a1"), "KIT-T901", t, &iso_string(t)), None);
    assert_eq!(reopen_state(&root, &row("a1"), "KIT-T902", t, ""), None);

    let body = "const m = await lib('hooks/lib/reopened.mjs'); return [['a1', 'a2'].map((id) => [m.resumeCovers(input.root, { id }, 'KIT-T901', 2), \
                m.reopenState(input.root, { id }, 'KIT-T901', { nowMs: input.now })])];";
    let theirs = node(&dir, &env_in(&dir), body, &json!({ "root": root, "now": t }));
    assert_eq!(theirs, json!([[[true, "active"], [false, "silent"]]]));
}

fn entry(at_ms: i64, content: Value, result: Value) -> String {
    json!({ "timestamp": iso_string(at_ms), "message": { "content": content }, "toolUseResult": result }).to_string()
}

#[test]
fn only_a_shell_that_can_still_be_alive_stays_listed() {
    let dir = TempDir::new("orphans");
    let env = env_in(&dir);
    let t = now();
    let transcript = [
        "<task-notification>\n<task-id>bdone</task-id>\nx\n<status>killed</status>\n</task-notification>".to_string(),
        entry(t - 1000, json!([{ "type": "tool_use", "id": "u1", "name": "Bash", "input": {} }]), Value::Null),
        entry(t + 1000, json!([{ "type": "tool_result", "tool_use_id": "u1", "content": "ok" }]), json!({ "stdout": "the very output\n", "stderr": "" })),
    ]
    .join("\n");
    let path = dir.write("projects/proj/s1.jsonl", &transcript);
    assert!(finished_tasks(&path).contains("bdone"));
    assert_eq!(foreground_returns(&path).len(), 1);
    assert!(finished_tasks("none").is_empty() && foreground_returns("none").is_empty());

    let row = |id: &str, command: &str, age_min: i64, output: &str| Orphan {
        id: id.to_string(),
        age_min,
        command: command.to_string(),
        session: "s1".to_string(),
        tasks_dir: dir.path("tasks"),
        file: dir.write(&format!("tasks/{id}.output"), output),
        pid: None,
        ppid: None,
        cmdline: String::new(),
        unverified: false,
    };
    let rows = vec![
        row("bdone", "python finished.py", 1, "x"),
        row("bfront", "python front.py", 2, "the very output\n"),
        row("blive", "python long_running_job.py", 3, "y"),
        row("bgone", "python vanished_program.py", 4, "z"),
        row("bunknown", "(command unknown)", 5, "w"),
    ];
    let processes = || Some(vec![OsProcess { pid: 7, ppid: 1, cmd: "python long_running_job.py".to_string() }]);
    let kept = verify_orphans(rows.clone(), &Verify { project: "proj", processes: &processes, now_ms: t, self_pid: 999, env: &env });
    let listed: Vec<(&str, Option<u32>, bool)> = kept.iter().map(|o| (o.id.as_str(), o.pid, o.unverified)).collect();
    assert_eq!(listed, [("bunknown", None, true), ("blive", Some(7), false)]);
    let none = || None;
    let later = Verify { project: "proj", processes: &none, now_ms: t + 3 * HOUR_MS, self_pid: 999, env: &env };
    assert!(verify_orphans(rows, &later).is_empty(), "silent for two hours is presumed dead");
}

/// Starts one `git`, which waits on its input and is ended in the test; it ends with the test too, as its input does.
#[test]
fn what_a_shell_came_to_is_asked_again_only_after_its_output_or_its_process_changed() {
    let dir = TempDir::new("orphans-kept");
    let env = env_in(&dir);
    let t = now();
    let row = |id: &str, command: &str| Orphan {
        id: id.to_string(),
        command: command.to_string(),
        session: "s1".to_string(),
        tasks_dir: dir.path("tasks"),
        file: dir.path(&format!("tasks/{id}.output")),
        ..Orphan::default()
    };
    let transcript = dir.write("projects/proj/s1.jsonl", "");
    for id in ["bended", "blive", "blater"] {
        dir.write(&format!("tasks/{id}.output"), "x");
    }
    let mut child = std::process::Command::new("git").args(["hash-object", "--stdin"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).spawn().expect("git");
    let asked = std::cell::Cell::new(0);
    let look = |rows: Vec<Orphan>, running: Option<u32>| {
        let processes = || {
            asked.set(asked.get() + 1);
            Some(running.iter().map(|&pid| OsProcess { pid, ppid: 1, cmd: "python long_running_job.py".to_string() }).collect())
        };
        asked.set(0);
        let kept = verify_orphans(rows, &Verify { project: "proj", processes: &processes, now_ms: t, self_pid: 0, env: &env });
        (kept.into_iter().map(|o| (o.id, o.pid)).collect::<Vec<_>>(), asked.get())
    };
    let both = || vec![row("bended", "python vanished_program.py"), row("blive", "python long_running_job.py")];
    let live = (vec![("blive".to_string(), Some(child.id()))], 1);
    assert_eq!(look(both(), Some(child.id())), live);
    assert_eq!(look(both(), None), (live.0.clone(), 0), "neither changed");

    dir.write("tasks/bended.output", "x and more");
    assert_eq!(look(both(), None), (live.0.clone(), 1), "one wrote on");

    child.kill().expect("ended");
    child.wait().expect("ended");
    assert_eq!(look(both(), None), (vec![], 1), "the other's process is gone");
    assert_eq!(look(both(), None), (vec![], 0));

    // The transcript is read on: a notice whose end comes later is still one notice.
    let later = || vec![row("blater", "(command unknown)")];
    assert_eq!(look(later(), None), (vec![("blater".to_string(), None)], 0));
    let notice = "<task-notification>\n<task-id>blater</task-id>\n";
    std::fs::write(&transcript, notice).expect("a transcript");
    assert_eq!(look(later(), None).0.len(), 1);
    std::fs::write(&transcript, format!("{notice}<status>completed</status>\n")).expect("a transcript");
    assert_eq!(look(later(), None), (vec![], 0));
}

#[test]
fn earlier_work_reads_as_the_javascript_reads_it() {
    let dir = TempDir::new("prior");
    let root = repo(&dir.path("repo"));
    dir.write("repo/stashed.rs", "s");
    dir.write("repo/f.rs", "fn f() { 1 }\n");
    git(&root, &["stash", "push", "-q", "-u", "-m", "parked"]);
    dir.write("repo/f.rs", "fn f() { 2 }\n");
    git(&root, &["stash", "push", "-q", "-m", "tracked only"]);
    dir.write("repo/src/new file.rs", "n");
    dir.write("repo/notes.bin", "not source");
    let env = env_in(&dir);
    let t = now() + 2 * HOUR_MS;
    let body = "const m = await lib('hooks/lib/prior-work.mjs'); return input.queries.map((q) => { const found = m.priorWork(input.root, q); return [found, m.priorWorkLines(found, { max: 1 })]; });";
    let paths = [vec![], vec!["src".to_string()], vec!["stashed.rs".to_string()], vec!["*".to_string()]];
    let queries: Vec<Value> = paths.iter().map(|p| json!({ "paths": p, "minAgeMs": 0, "now": t })).collect();
    let ours: Vec<Value> = paths
        .iter()
        .map(|p| {
            let found = prior_work(&root, &Query { paths: p, min_age_ms: 0.0, now_ms: t }, &env);
            let untracked: Vec<Value> = found.untracked.iter().map(|u| json!({ "path": u.path, "ageMs": u.age_ms })).collect();
            let stashes: Vec<Value> = found.stashes.iter().map(|s| json!({ "ref": s.reference, "subject": s.subject, "ageMs": s.age_ms, "files": s.files })).collect();
            json!([{ "untracked": untracked, "stashes": stashes }, prior_work_lines(&found, 1)])
        })
        .collect();
    let event = env.for_event();
    assert_eq!(prior_work(&root, &Query { paths: &[], min_age_ms: 0.0, now_ms: t }, &event).stashes.len(), 2);
    let started = event.programs();
    assert_eq!(started.len(), 4, "one git for the modules, the untracked files, the stashes and their saved files: {started:?}");
    let theirs = node(&dir, &env, body, &json!({ "root": root, "queries": queries }));
    let whole = |v: &Value| {
        let mut v = v.clone();
        for query in v.as_array_mut().into_iter().flatten() {
            for item in query[0]["untracked"].as_array_mut().into_iter().flatten() {
                item["ageMs"] = json!(item["ageMs"].as_f64().map(|ms| (ms / 1000.0).floor()));
            }
            for item in query[0]["stashes"].as_array_mut().into_iter().flatten() {
                item["ageMs"] = json!(item["ageMs"].as_f64().map(|ms| (ms / 1000.0).floor()));
            }
        }
        v
    };
    assert_eq!(whole(&json!(ours)), whole(&theirs));
    assert_eq!(ours[0][0]["untracked"].as_array().map(Vec::len), Some(1));
    assert_eq!(ours[0][0]["stashes"].as_array().map(Vec::len), Some(2));
    assert_eq!((format_age(90_000_000.0), format_age(7_200_000.0), format_age(-5.0)), ("1d".into(), "2h".into(), "0m".into()));
}

#[test]
fn a_fresh_commit_and_an_unledgered_edit_show_a_live_session() {
    let dir = TempDir::new("live");
    let root = repo(&dir.path("repo"));
    let env = env_in(&dir);
    let turns = TurnStore { dir: dir.path("turns"), uid: None, dry_run: false };
    dir.write("repo/f.rs", "fn f() { 1 }\n");
    dir.write("repo/g.rs", "g");
    let seen = liveness(&root, 30.0, now(), &turns, &env);
    assert_eq!(seen.commit.map(|c| (c.subject, c.author, c.minutes)), Some(("f".to_string(), "t".to_string(), 0)));
    assert_eq!(seen.dirty, ["f.rs", "g.rs"]);
    assert!(recent_commits(&root, 30.0, now() + HOUR_MS, &env).is_some_and(|c| c.is_empty()), "outside the window");
    assert!(recent_commits(&dir.path("absent"), 30.0, now(), &env).is_some_and(|c| c.is_empty()));
}
