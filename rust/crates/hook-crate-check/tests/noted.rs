//! A compile that failed is noted however it was run, and only a proven pass takes its mark away.

use hook_core::testing::{TestCall, TEST_NOW_MS};
use hook_crate_check::CHECK;
use hook_file_rules::broken_crates::Markers;
use hook_parity::{Pair, Side};
use kit_store::checkout_holder::{holders_dir, Beat, Claim, Holders};
use serde_json::{json, Value};
use tree_changes::turns_of;

const MANIFEST: &str = "[package]\nname = \"one\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n";
const BROKEN: &str = "src/lib.rs:1:15: error[E0425]: cannot find value `x`\nerror: could not compile `one` (lib) due to 1 previous error\n";
const REDIRECTED: &str = "cargo check > target/c.txt 2>&1; echo exit=$?";
const RUN: &str = "run-20261227100000-aaaa";

fn game() -> Pair {
    let pair = Pair::new(|side: &Side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"T\"\n");
        side.write("repo/Cargo.toml", MANIFEST);
        side.write("repo/src/lib.rs", "pub fn a() { x }\n");
    });
    pair.sides[1].git(&["add", "-A"]);
    pair
}

fn judged(side: &Side, event: &str, command: &str, said: &str) {
    let mut payload = json!({ "hook_event_name": event, "session_id": "s", "cwd": side.repo, "tool_name": "Bash", "agent_id": "a1", "tool_input": { "command": command } });
    match event {
        "PostToolUseFailure" => payload["error"] = Value::from(said),
        _ => payload["tool_response"] = json!({ "stdout": said, "stderr": "" }),
    }
    let mut call = TestCall::new(payload).cwd(&side.repo).build();
    call.env = side.env.for_event();
    hook_core::judged(CHECK, &call).expect("the check runs");
}

/// The failing file of the one mark, empty when nothing is marked.
fn marked(side: &Side) -> String {
    let fixture = std::path::Path::new(&side.repo).parent().expect("a fixture");
    let entries = std::fs::read_dir(fixture.join("home/.claude/claude-kit-build-slots/broken-crates"));
    let first = entries.ok().and_then(|mut list| list.find_map(Result::ok));
    let mark: Option<Value> = first.and_then(|entry| serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok());
    mark.and_then(|mark| mark["file"].as_str().map(str::to_string)).unwrap_or_default()
}

fn run_record(side: &Side, started: &str) {
    let out = format!("{}/target/t.txt", side.repo);
    side.write("repo/target/t.txt", BROKEN);
    let record = json!({ "command": "cargo check --message-format short", "cwd": side.repo, "out": out, "writer": "s|a1", "status": "ended", "exit": 101, "startedAt": started, "waitedS": 0 });
    side.write(&format!("repo/target/broker/runs/{RUN}.json"), &record.to_string());
}

#[test]
fn a_redirected_check_that_failed_leaves_the_mark() {
    let pair = game();
    let side = &pair.sides[1];
    judged(side, "PostToolUse", "cargo check", BROKEN);
    assert!(marked(side).ends_with("src/lib.rs"));
    judged(side, "PostToolUse", REDIRECTED, "exit=101\n33 target/c.txt\n");
    assert!(marked(side).ends_with("src/lib.rs"), "a check that exited 101 is no pass");
    judged(side, "PostToolUse", "cargo check 2>&1 | tail -1", "");
    assert!(marked(side).ends_with("src/lib.rs"), "silence over an untouched file is no pass");
}

/// Its sources compile; a fault of the sources beside it still counts.
#[test]
fn a_crate_that_only_failed_to_link_is_not_marked() {
    const LINK: &str = "error: linking with `rust-lld.exe` failed: exit code: 1\n  = note: rust-lld: error: undefined symbol: anon.abb7.38.llvm.1001\n\nerror: could not compile `one` (test \"t\") due to 1 previous error; 2 warnings emitted\n";
    let pair = game();
    let side = &pair.sides[1];
    let marks = || Markers::of(&side.env).read(TEST_NOW_MS).len();
    judged(side, "PostToolUseFailure", "cargo test --test t", LINK);
    assert_eq!(marks(), 0);
    judged(side, "PostToolUseFailure", "cargo test", &format!("{LINK}{BROKEN}"));
    assert_eq!(marks(), 1);
}

/// What a stop of writer `s|a1` is told after it edited `src/mine.rs` and ran a redirected check that failed in
/// `src/lib.rs`, which `holder` has claimed. The check's text is in the file its output went to.
fn told_at_stop(holder: &str, said: &str) -> String {
    let pair = game();
    let side = &pair.sides[1];
    side.write("repo/src/mine.rs", "pub fn b() {}\n");
    side.write("repo/target/c.txt", said);
    let mut payload = json!({ "hook_event_name": "PostToolUse", "session_id": "s", "cwd": side.repo, "tool_name": "Bash", "agent_id": "a1", "tool_input": { "command": REDIRECTED }, "tool_response": { "stdout": "exit=101\n" } });
    let mut call = TestCall::new(payload.clone()).cwd(&side.repo).build();
    call.env = side.env.for_event();
    let holders = Holders { dir: holders_dir(&call.env) };
    let now = call.clock.now_ms;
    turns_of(&call).append_record(&side.repo, "toolwrites", &json!({ "w": "s|a1", "p": "src/mine.rs", "ts": now - 1 }));
    holders.beat(&Beat { tree: &side.repo, session: "s", label: "subagent", agent: holder, origin: &side.repo, edited: "src/lib.rs", now_ms: now });
    holders.claim_file(&Claim { tree: &side.repo, session: "s", agent: holder, label: "subagent", rel: "src/lib.rs", head: "", now_ms: now });
    CHECK.run(&call).expect("the check runs");
    payload["hook_event_name"] = Value::from("SubagentStop");
    let mut stop = TestCall::new(payload).cwd(&side.repo).build();
    stop.env = side.env.for_event();
    CHECK.run(&stop).expect("the stop runs").refusal.unwrap_or_default()
}

#[test]
fn a_check_that_failed_only_in_another_writers_files_lets_its_writer_stop() {
    assert_eq!(told_at_stop("a2", BROKEN), "");
    let own = told_at_stop("a1", BROKEN);
    assert!(own.contains("your last cargo check of it FAILED"), "{own}");
}

/// Writer `a1` and `a2` edit a file each after `a3`'s passing check, and `a2`'s check then fails in its own file.
#[test]
fn a_break_two_writers_edits_cross_is_put_on_neither() {
    let pair = game();
    let side = &pair.sides[1];
    let call = |agent: &str, command: &str, said: &str| {
        let payload = json!({ "hook_event_name": "PostToolUse", "session_id": "s", "cwd": side.repo, "tool_name": "Bash", "agent_id": agent, "tool_input": { "command": command }, "tool_response": { "stdout": said, "stderr": "" } });
        let mut call = TestCall::new(payload).cwd(&side.repo).build();
        call.env = side.env.for_event();
        call
    };
    let passed = call("a3", "cargo check", "    Finished dev profile\n");
    CHECK.run(&passed).expect("the pass runs");
    for (agent, file) in [("a1", "src/one.rs"), ("a2", "src/two.rs")] {
        side.write(&format!("repo/{file}"), "pub fn b() {}\n");
        let edit = json!({ "w": format!("s|{agent}"), "p": file, "ts": passed.clock.now_ms + 1, "c": true });
        turns_of(&passed).append_record(&side.repo, "toolwrites", &edit);
    }
    let broken = "error[E0425]: cannot find value `x`\n --> src/two.rs:1:1\nerror: could not compile `one` (lib) due to 1 previous error\n";
    let mut failing = call("a2", "cargo check", broken);
    failing.clock.now_ms += 2;
    let answered = CHECK.run(&failing).expect("the failure runs");
    let said = format!("{answered:?}");
    assert!(!said.contains("not your edit"), "{said}");
    let markers = Markers::of(&passed.env);
    let now = failing.clock.now_ms;
    for writer in ["s|a1", "s|a2"] {
        let mine = markers.broken_for(writer, now);
        assert_eq!(mine.first().map(|m| m.candidates.clone()), Some(vec!["s|a1".to_string(), "s|a2".to_string()]), "{writer}");
        assert_eq!(mine[0].editors, ["s|a2"], "the failing file is its own");
    }
    let stop = |agent: &str| {
        let payload = json!({ "hook_event_name": "SubagentStop", "session_id": "s", "cwd": side.repo, "agent_id": agent });
        let mut stopped = TestCall::new(payload).cwd(&side.repo).build();
        stopped.env = passed.env.clone();
        CHECK.run(&stopped).expect("the stop runs").refusal.unwrap_or_default()
    };
    let told = stop("a1");
    assert!(!told.contains("E0425"), "{told}");
    let told = stop("a2");
    assert!(told.contains("E0425") && told.contains("edited by writer s|a2"), "{told}");
    assert!(markers.broken_for("s|a2", now).is_empty(), "told once");
}

/// `a1` edited `src/place.rs` before the commit that holds it and had a later edit of it refused; `a2`'s edit since then
/// is the one the compiler's error line names (KIT-T2735).
#[test]
fn a_file_another_writer_changed_since_its_last_commit_is_not_the_earlier_editors() {
    const FAILED: &str = "src/place.rs:1:15: error[E0425]: cannot find value `EVERY_M`\nerror: could not compile `one` (lib test) due to 1 previous error\n";
    const HOUR_MS: i64 = 60 * 60 * 1000;
    let pair = game();
    let side = &pair.sides[1];
    let now = kit_base::Clock::system().now_ms;
    let call = |payload: Value| {
        let mut call = TestCall::new(payload).cwd(&side.repo).now_ms(now + HOUR_MS).build();
        call.env = side.env.for_event();
        call
    };
    let shell = || call(json!({ "hook_event_name": "PostToolUse", "session_id": "s", "cwd": side.repo, "tool_name": "Bash", "agent_id": "a1", "tool_input": { "command": "cargo test" }, "tool_response": { "stdout": FAILED, "stderr": "" } }));
    let edit = |writer: &str, file: &str, ts: i64, landed: bool| {
        turns_of(&shell()).append_record(&side.repo, "toolwrites", &json!({ "w": format!("s|{writer}"), "p": file, "ts": ts, "c": landed, "h": "gone" }));
    };
    side.write("repo/src/place.rs", "pub fn a() {}\n");
    edit("a1", "src/place.rs", now - HOUR_MS, true);
    side.git(&["add", "-A"]);
    side.git(&["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-qm", "x"]);
    side.write("repo/src/place.rs", "pub fn a() { EVERY_M }\n");
    side.write("repo/src/mine.rs", "pub fn b() {}\n");
    edit("a2", "src/place.rs", now + HOUR_MS / 2, true);
    edit("a1", "src/mine.rs", now + HOUR_MS / 2, true);
    edit("a1", "src/place.rs", now + HOUR_MS / 2, false);

    CHECK.run(&shell()).expect("the failure runs");
    let markers = Markers::of(&side.env).read(now + HOUR_MS);
    assert_eq!(markers.first().map(|m| m.editors.clone()), Some(vec!["s|a2".to_string()]), "{markers:?}");
    let back = call(json!({ "hook_event_name": "PreToolUse", "session_id": "s", "cwd": side.repo, "tool_name": "SubagentHandback", "agent_id": "a1", "tool_input": { "message": "done" } }));
    assert_eq!(CHECK.run(&back).expect("the hand-back runs").refusal, None);
}

#[test]
fn a_check_that_proves_it_passed_takes_the_mark_away() {
    for (command, said) in [(REDIRECTED, "exit=0\n"), ("cargo check", ""), ("cargo check 2>&1 | grep Finished", "    Finished dev profile\n")] {
        let pair = game();
        let side = &pair.sides[1];
        judged(side, "PostToolUse", "cargo check", BROKEN);
        judged(side, "PostToolUse", command, said);
        assert_eq!(marked(side), "", "{command}: {said}");
    }
}

#[test]
fn a_filtered_check_after_the_failing_file_changed_takes_the_mark_away() {
    let pair = game();
    let side = &pair.sides[1];
    judged(side, "PostToolUse", "cargo check", BROKEN);
    side.write("repo/src/lib.rs", "pub fn a() {}\n");
    judged(side, "PostToolUse", "cargo check 2>&1 | grep -c warning", "0\n");
    assert_eq!(marked(side), "");
}

#[test]
fn a_call_that_exits_non_zero_is_noted() {
    let pair = game();
    let side = &pair.sides[1];
    judged(side, "PostToolUseFailure", "cargo check", &format!("Exit code 101\n{BROKEN}"));
    assert!(marked(side).ends_with("src/lib.rs"));
}

#[test]
fn a_detached_check_still_running_is_kept_as_sent() {
    let pair = game();
    let side = &pair.sides[1];
    judged(side, "PostToolUse", "builds --run \"cargo check\" --out target/t.txt", "still running");
    let state = std::path::Path::new(&side.repo).parent().expect("a fixture").join("state");
    let names = std::fs::read_dir(state).expect("state").flatten().map(|entry| entry.file_name().to_string_lossy().into_owned());
    assert!(names.into_iter().any(|name| name.contains("compile-sent-s-a1")));
}

#[test]
fn a_private_compile_of_unlinked_files_neither_marks_the_crate_nor_clears_it() {
    let private = "cargo rustc -p one --lib --profile check -- --cfg wip_a1";
    let pair = game();
    let side = &pair.sides[1];
    judged(side, "PostToolUseFailure", private, &format!("Exit code 101\n{BROKEN}"));
    assert_eq!(marked(side), "");
    judged(side, "PostToolUse", "cargo check", BROKEN);
    judged(side, "PostToolUse", private, "    Finished dev profile\n");
    assert!(marked(side).ends_with("src/lib.rs"));
    // Its pass is kept apart, for the edit that drops the cfg line (KIT-T2557).
    let state = std::path::Path::new(&side.repo).parent().expect("a fixture").join("state");
    let kept = || std::fs::read_dir(&state).into_iter().flatten().flatten().map(|entry| entry.path()).find(|path| path.to_string_lossy().contains("private-check-"));
    std::fs::remove_file(kept().expect("kept")).expect("removed");
    // The filter the hint's reader puts behind it drops cargo's closing line.
    judged(side, "PostToolUse", &format!("{private} 2>&1 | grep -E ^error"), "");
    assert!(kept().is_some(), "a filtered pass is kept too");
}

#[test]
fn a_failed_detached_run_is_noted_when_it_ends_in_the_call_and_when_its_result_is_read() {
    let ran = format!("run {RUN}: cargo check --message-format short\n  ended with exit 101 after 81 s\n");
    let plain = [String::from("builds --run \"cargo check\" --out target/t.txt"), format!("builds --result {RUN}")];
    let through_kit = plain.clone().map(|command| format!("kit {command}"));
    for command in plain.into_iter().chain(through_kit) {
        let pair = game();
        let side = &pair.sides[1];
        run_record(side, "2099-01-01T00:00:00.000Z");
        judged(side, "PostToolUse", &command, &ran);
        assert!(marked(side).ends_with("src/lib.rs"), "{command}");
    }
}

#[test]
fn an_old_run_of_sources_since_changed_marks_nothing() {
    let pair = game();
    let side = &pair.sides[1];
    run_record(side, "2020-01-01T00:00:00.000Z");
    judged(side, "PostToolUse", &format!("builds --result {RUN}"), "");
    assert_eq!(marked(side), "");
}
