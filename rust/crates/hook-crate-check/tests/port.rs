use hook_core::testing::{TempDir, TestCall};
use hook_crate_check::{CHECK, HANDBACK};
use hook_parity::{Pair, Report, Side};
use serde_json::{json, Value};

const CONFIG: &str = "ids:\n  key: \"T\"\n";
const MANIFEST: &str = "[package]\nname = \"one\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n";

fn seed(side: &Side) {
    side.write("repo/.ai/config.yml", CONFIG);
    side.write("repo/Cargo.toml", MANIFEST);
    side.write("repo/src/lib.rs", "pub fn a() {}\n");
}

fn payload(side: &Side, event: &str, fields: &Value) -> Value {
    let mut payload = json!({ "hook_event_name": event, "session_id": "parity", "cwd": side.repo, "tool_name": "Bash" });
    fields.as_object().into_iter().flatten().for_each(|(key, value)| payload[key] = value.clone());
    payload
}

/// State and marker file names hold each fixture's own path, which the comparison does not blank; status and texts come
/// first, and [`marker_of`] compares a marker's words.
fn assert_same(report: &Report) {
    let by_name = |why: &String| why.contains(" differs: state/") || why.contains("/broken-crates/");
    assert!(report.verdict.as_ref().err().is_none_or(by_name), "{:?}", report.verdict);
}

/// The error, writer and checker of the one marker of a fixture, the name of its failing file and that file's hash.
fn marker_of(side: &Side) -> Option<[Value; 5]> {
    let fixture = std::path::Path::new(&side.repo).parent()?;
    let entries = std::fs::read_dir(fixture.join("home/.claude/claude-kit-build-slots/broken-crates")).ok()?;
    let marker: Value = serde_json::from_slice(&std::fs::read(entries.flatten().next()?.path()).ok()?).ok()?;
    let inside = marker["file"].as_str().and_then(|file| file.rsplit_once("/repo/")).map_or(Value::Null, |(_, rel)| Value::from(rel));
    Some([marker["error"].clone(), marker["writer"].clone(), marker["checker"].clone(), inside, marker["hash"].clone()])
}

fn ran(command: &str, output: &str) -> Value {
    json!({ "tool_input": { "command": command }, "tool_response": { "stdout": output, "stderr": "" }, "agent_id": "a1" })
}

#[test]
fn a_check_a_failure_and_a_stop_answer_as_the_hook_does() {
    for (command, output) in [
        ("cargo check", "    Finished dev profile\n"),
        ("cargo check", "error[E0425]: cannot find value `x`\n --> src/lib.rs:1:15\nerror: could not compile `one` (lib) due to 1 previous error\n"),
        ("cargo check", "error: could not compile `one`\nexit=124\n"),
        ("ls", ""),
        ("builds --result run-none", ""),
    ] {
        let pair = Pair::new(seed);
        assert_same(&pair.compare(CHECK, |side| payload(side, "PostToolUse", &ran(command, output))));
        assert_eq!(marker_of(&pair.sides[1]), marker_of(&pair.sides[0]), "{command}: {output}");
    }
}

/// A committed fixture whose `src/lib.rs` `writer` has since changed, with that edit on record.
fn edited_by(writer: &str) -> Pair {
    let mut pair = Pair::new(seed);
    for side in &mut pair.sides {
        // The commit is older than the edit on record, as it is where that edit is what stands uncommitted.
        side.env.set("GIT_COMMITTER_DATE", "@0 +0000");
        side.git(&["add", "-A"]);
        side.git(&["-c", "user.email=a@b", "-c", "user.name=a", "commit", "-qm", "seed"]);
        side.write("repo/src/lib.rs", "pub fn b() {}\n");
        let state = std::path::Path::new(&side.repo).parent().expect("a fixture").join("state");
        std::fs::create_dir_all(&state).expect("a state folder");
        let key = side.repo.replace([':', '\\', '/', ' '], "-");
        let line = json!({ "p": "src/lib.rs", "h": "x", "ts": 10, "w": writer });
        std::fs::write(state.join(format!("{}.toolwrites.jsonl", key.trim_start_matches('-'))), format!("{line}\n")).expect("a ledger");
    }
    pair
}

#[test]
fn a_failure_in_another_writers_file_refuses_as_the_hook_does() {
    let pair = edited_by("parity|b2");
    let failed = "error[E0425]: cannot find value `x`\n --> src/lib.rs:1:15\nerror: could not compile `one` (lib) due to 1 previous error\n";
    let report = pair.compare(CHECK, |side| payload(side, "PostToolUse", &ran("cargo check", failed)));
    assert_same(&report);
    assert_eq!((report.javascript.status, report.rust.status), (2, 2), "{}", report.javascript.stderr);
    assert!(report.rust.stderr.contains("Crates this failure waits on"), "{}", report.rust.stderr);
    let marker = marker_of(&pair.sides[1]).expect("a marker");
    assert_eq!(Some(&marker), marker_of(&pair.sides[0]).as_ref());
    assert_eq!((marker[3].as_str(), marker[4].as_str().map(str::len)), (Some("src/lib.rs"), Some(40)), "the queue reads the failing file off it");
}

#[test]
fn an_edited_crate_nobody_checked_holds_the_stop_until_a_check_covers_it() {
    let pair = edited_by("parity|a1");
    let stop = |side: &Side| payload(side, "SubagentStop", &json!({ "agent_id": "a1" }));
    let report = pair.compare(CHECK, stop);
    assert_same(&report);
    assert_eq!(report.javascript.status, 2, "{}", report.javascript.stderr);
    assert_same(&pair.compare(CHECK, |side| payload(side, "PostToolUse", &ran("cargo check", "Finished\n"))));
    let after = pair.compare(CHECK, stop);
    assert_same(&after);
    assert_eq!(after.javascript.status, 0, "{}", after.javascript.stderr);
}

/// The programs a stop of `parity|a1` started and what it refused with.
fn stop_of(side: &Side) -> (u32, String) {
    let payload = json!({ "hook_event_name": "SubagentStop", "session_id": "parity", "cwd": side.repo, "agent_id": "a1" });
    let mut call = TestCall::new(payload).cwd(&side.repo).build();
    call.env = side.env.for_event();
    let said = CHECK.run(&call).expect("the check runs").refusal.unwrap_or_default();
    (call.env.starts() + call.env.shared_starts(), said)
}

#[test]
fn a_stop_reads_a_workspace_once_however_many_builds_the_agent_ran() {
    let pair = edited_by("parity|a1");
    let side = &pair.sides[1];
    let run = |i: usize, exit: i64| {
        let record = json!({ "command": "cargo check", "cwd": side.repo, "writer": "parity|a1", "status": "ended", "exit": exit, "startedAt": format!("2026-12-27T10:00:{i:02}.000Z") });
        side.write(&format!("repo/target/broker/runs/run-20261227100{i:03}-aaaa.json"), &record.to_string());
    };
    (0..12).for_each(|i| run(i, 1));
    let (_, failing) = stop_of(side);
    assert!(failing.contains("no cargo check after your last edit"), "twelve failed runs vouch for nothing: {failing}");
    (0..12).for_each(|i| run(i, 0));
    let (starts, said) = stop_of(side);
    assert_eq!(said, "", "the green runs cover the edit");
    assert!(starts <= 4, "{starts} programs for twelve runs of one workspace");
}

/// The report reaches the caller at the hand-back, before any stop, so the hand-back is what waits.
#[test]
fn a_report_with_an_edit_newer_than_its_check_is_held_once_until_the_check_runs() {
    let pair = edited_by("parity|a1");
    let side = &pair.sides[1];
    let hand_back = || {
        let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "parity", "cwd": side.repo, "tool_name": "SubagentHandback", "agent_id": "a1" });
        let mut call = TestCall::new(payload).cwd(&side.repo).build();
        call.env = side.env.for_event();
        HANDBACK.run(&call).expect("the check runs").refusal.unwrap_or_default()
    };
    let held = hand_back();
    assert!(held.contains("report was not delivered") && held.contains("no cargo check after your last edit"), "{held}");
    assert_eq!(hand_back(), "", "the second delivery of the same state passes");
}

/// Another writer's uncommitted error is theirs even once its claim has lapsed: the checker never touched the file.
#[test]
fn a_failure_in_a_file_another_writer_left_uncommitted_is_not_the_checkers() {
    let pair = edited_by("parity|b2");
    let side = &pair.sides[1];
    let repo = std::path::Path::new(&side.repo);
    side.write("repo/src/own.rs", "pub fn mine() {}\n");
    let state = repo.parent().expect("a fixture").join("state");
    let key = side.repo.replace([':', '\\', '/', ' '], "-");
    let ledger = state.join(format!("{}.toolwrites.jsonl", key.trim_start_matches('-')));
    let mine = json!({ "p": "src/own.rs", "h": "y", "ts": 11, "w": "parity|a1" });
    let rows = std::fs::read_to_string(&ledger).expect("a ledger");
    std::fs::write(&ledger, format!("{rows}{mine}\n")).expect("a ledger");
    let run = |payload: Value| {
        let mut call = TestCall::new(payload).cwd(&side.repo).build();
        call.env = side.env.for_event();
        CHECK.run(&call).expect("the check runs").refusal.unwrap_or_default()
    };
    let failed = "error[E0432]: unresolved import `super::launcher`\n --> src/lib.rs:1:5\nerror: could not compile `one` (lib) due to 1 previous error\n";
    let mut check = json!({ "hook_event_name": "PostToolUse", "session_id": "parity", "cwd": side.repo, "agent_id": "a1" });
    check.as_object_mut().expect("fields").extend(ran("cargo check", failed).as_object().expect("fields").clone());
    run(check);
    let stopped = run(json!({ "hook_event_name": "SubagentStop", "session_id": "parity", "cwd": side.repo, "agent_id": "a1" }));
    assert!(!stopped.contains("FAILED"), "{stopped}");
}

/// A queued build lets the hand-back through, and the crate is named unchecked to the coordinator, once.
#[test]
fn a_hand_back_on_a_build_still_queued_names_the_crate_unchecked() {
    let pair = edited_by("parity|a1");
    let side = &pair.sides[1];
    let started = kit_base::iso_time::iso_string(std::time::UNIX_EPOCH.elapsed().expect("clock").as_millis() as i64);
    let record = json!({ "command": "cargo check", "cwd": side.repo, "writer": "parity|a1", "status": "running", "limitS": 900, "startedAt": started });
    side.write("repo/target/broker/runs/run-20261229000000-aaaa.json", &record.to_string());
    let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "parity", "cwd": side.repo, "tool_name": "SubagentHandback", "agent_id": "a1" });
    let mut call = TestCall::new(payload).cwd(&side.repo).build();
    call.env = side.env.for_event();
    assert_eq!(HANDBACK.run(&call).expect("the check runs").refusal, None, "nothing is refused");
    let starts = call.env.starts() + call.env.shared_starts();
    assert!(starts <= 4, "{starts} programs, the budget of a hand-back is 4");
    let tell = || kit_store::unchecked_handbacks::tell(&tree_changes::turns_of(&call), &call.root(), "parity");
    let lines = tell();
    assert!(lines.len() == 1 && lines[0].contains("agent a1") && lines[0].contains("still queued or running"), "{lines:?}");
    assert_eq!(tell(), Vec::<String>::new());
    // The run outlives its agent; how it ends is told once.
    let done = json!({ "status": "ended", "exit": 101, "id": "run-20261229000000-aaaa" });
    side.write("repo/target/broker/runs/run-20261229000000-aaaa.json", &done.to_string());
    let after = tell();
    assert!(after.len() == 1 && after[0].contains("agent a1") && after[0].contains("FAILED"), "{after:?}");
    assert_eq!(tell(), Vec::<String>::new());
}

/// A check another writer's call proves covers this writer's edit when it began after the edit; one still running
/// vouches for nobody else.
#[test]
fn another_writers_later_check_lets_the_stop_through() {
    let pair = edited_by("parity|a1");
    let side = &pair.sides[1];
    let check = |duration_ms: Option<i64>| {
        let mut fields = ran("cargo check", "    Finished dev profile\n");
        fields["agent_id"] = Value::from("c9");
        if let Some(ms) = duration_ms {
            fields["duration_ms"] = Value::from(ms);
        }
        let mut call = TestCall::new(payload(side, "PostToolUse", &fields)).cwd(&side.repo).build();
        call.env = side.env.for_event();
        CHECK.run(&call).expect("the check runs");
    };
    let started = kit_base::iso_time::iso_string(std::time::UNIX_EPOCH.elapsed().expect("clock").as_millis() as i64);
    let running = json!({ "command": "cargo check", "cwd": side.repo, "writer": "parity|c9", "status": "running", "limitS": 900, "startedAt": started });
    side.write("repo/target/broker/runs/run-20261229000000-bbbb.json", &running.to_string());
    check(None);
    assert!(stop_of(side).1.contains("no cargo check after your last edit"), "a check of unknown length proves no start");
    check(Some(1_000));
    assert_eq!(stop_of(side).1, "");
}

#[test]
fn a_call_that_compiles_nothing_and_a_stop_with_nothing_edited_start_nothing() {
    let repo = TempDir::new("crates");
    repo.write(".ai/config.yml", CONFIG);
    for event in [
        json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "git status" } }),
        json!({ "hook_event_name": "SubagentStop", "session_id": "s", "agent_id": "a1" }),
    ] {
        let call = TestCall::new(event).cwd(&repo.path("")).env("CLAUDE_KIT_TURN_STATE", &repo.path("state")).env("CLAUDE_KIT_BUILD_SLOT_DIR", &repo.path("slots"));
        call.assert_within(CHECK, hook_core::Budget::ORDINARY).expect("judged");
    }
}
