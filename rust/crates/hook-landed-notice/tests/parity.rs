//! The port and hooks/landed-notice.mjs on a repo with a commit that is not pushed, and what a prompt costs when there
//! is nothing to push.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Budget;
use hook_landed_notice::pending::pending;
use hook_landed_notice::CHECK;
use hook_parity::{kit_root, Pair, Side};
use kit_base::Env;
use serde_json::json;

const CONFIG: &str = "ids:\n  key: \"KIT\"\n";

fn commit(side: &Side, file: &str, subject: &str) {
    side.write(&format!("repo/{file}"), "x\n");
    side.git(&["add", "-A"]);
    side.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", subject]);
}

/// The two fixtures' commits differ only in their time, so in their shas.
fn without_shas(out: &str) -> Vec<String> {
    out.lines().map(|line| line.split(' ').filter(|word| !(word.len() == 8 && word.bytes().all(|b| b.is_ascii_hexdigit()))).collect::<Vec<_>>().join(" ")).collect()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_millis() as i64
}

#[test]
fn the_port_answers_as_the_hook_does() {
    let pair = Pair::new(|side| {
        side.write("repo/.ai/config.yml", CONFIG);
        commit(side, "a.rs", "first (implements KIT-T1)");
        side.git(&["remote", "add", "origin", "."]);
        side.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        commit(side, "b.rs", "second (implements KIT-T2)");
    });
    let report = pair.compare(CHECK, |side| json!({ "hook_event_name": "UserPromptSubmit", "session_id": "parity", "cwd": side.repo, "prompt": "what landed?" }));
    assert!(report.javascript.stdout.contains("second (implements KIT-T2)"), "the case meant to speak does: {:?}", report.javascript);
    assert_eq!(without_shas(&report.rust.stdout), without_shas(&report.javascript.stdout));
    assert_eq!(report.rust.status, report.javascript.status);
}

#[test]
fn a_prompt_in_a_pushed_repo_starts_no_program() {
    let dir = TempDir::new("landed");
    dir.write("repo/.ai/config.yml", CONFIG);
    let repo = dir.path("repo");
    let machine = Env::from_process();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["add", "-A"],
        &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "one"],
        &["remote", "add", "origin", "."],
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    ] {
        let done = kit_base::exec::git_try(args, &repo, &machine);
        assert!(done.ok, "{args:?}: {}", done.out);
    }
    let event = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s1", "prompt": "hello" });
    let call = TestCall::new(event).cwd(&repo).kit_root(&kit_root()).env("CLAUDE_KIT_TURN_STATE", &dir.path("state"));
    call.assert_within(CHECK, Budget { starts: 0, ..CHECK.budget() }).expect("the check runs");
}

#[test]
fn a_hand_back_is_told_this_turns_commits_as_the_hook_tells_them() {
    let pair = Pair::new(|side| {
        side.write("repo/.ai/config.yml", CONFIG);
        let turn = kit_base::iso_time::iso_string(now_ms() - 3_600_000);
        side.write("t.jsonl", &format!("{}\n", json!({ "type": "user", "timestamp": turn, "message": { "content": "go" } })));
        commit(side, "a.rs", "first (implements KIT-T1)");
    });
    let report = pair.compare(CHECK, |side| {
        json!({ "hook_event_name": "PostToolUse", "tool_name": "Agent", "session_id": "parity", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) })
    });
    assert!(report.javascript.stdout.contains("first (implements KIT-T1)"), "the case meant to speak does: {:?}", report.javascript);
    assert_eq!(without_shas(&report.rust.stdout), without_shas(&report.javascript.stdout));
    assert_eq!(report.rust.status, report.javascript.status);
}

#[test]
fn an_unpushed_repo_starts_git_only_when_a_ref_moved() {
    let dir = TempDir::new("unpushed");
    dir.write("repo/.ai/config.yml", CONFIG);
    dir.write("t.jsonl", "{\"type\":\"user\",\"timestamp\":\"2026-06-15T09:00:00.000Z\",\"message\":{\"content\":\"go\"}}\n");
    let repo = dir.path("repo");
    let machine = Env::from_process();
    let git = |args: &[&str]| {
        let done = kit_base::exec::git_try(args, &repo, &machine);
        assert!(done.ok, "{args:?}: {}", done.out);
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["add", "-A"]);
    git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "one"]);
    git(&["remote", "add", "origin", "."]);
    for event in ["UserPromptSubmit", "PostToolUse"] {
        let payload = json!({ "hook_event_name": event, "tool_name": "Agent", "session_id": event, "prompt": "hello", "transcript_path": dir.path("t.jsonl") });
        let call = || TestCall::new(payload.clone()).cwd(&repo).kit_root(&kit_root()).env("CLAUDE_KIT_TURN_STATE", &dir.path("state"));
        call().run(CHECK).expect("the check runs");
        call().assert_within(CHECK, Budget { starts: 0, ..CHECK.budget() }).expect("the check runs");
    }
    dir.write("repo/b.rs", "x\n");
    git(&["add", "-A"]);
    git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "two, a new one"]);
    let payload = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "UserPromptSubmit", "prompt": "hello" });
    let call = TestCall::new(payload).cwd(&repo).kit_root(&kit_root()).env("CLAUDE_KIT_TURN_STATE", &dir.path("state"));
    let answer = call.run(CHECK).expect("the check runs");
    assert!(format!("{answer:?}").contains("two, a new one"), "a moved HEAD is asked about again: {answer:?}");
}

#[test]
fn a_git_that_failed_is_asked_again_and_not_remembered_as_nothing() {
    let dir = TempDir::new("landed-failed");
    dir.write("repo/a.rs", "x\n");
    let repo = dir.path("repo");
    let machine = Env::from_process();
    for args in [&["init", "-q", "-b", "main"][..], &["add", "-A"], &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "one"], &["remote", "add", "origin", "."]] {
        assert!(kit_base::exec::git_try(args, &repo, &machine).ok, "{args:?}");
    }
    let mut no_git = machine.clone();
    // Git ends at once on a count that is no number.
    no_git.set("GIT_CONFIG_COUNT", "x");
    let mut memo = json!({});
    let all = |shas: Vec<String>| shas;
    let turn = now_ms() - 60_000;
    let hidden = pending(&repo, turn, &no_git, &mut memo, &all);
    assert!(hidden.is_empty() && memo[&repo]["unpushed"].is_null() && memo[&repo]["turn"].is_null(), "{memo}");
    assert_eq!(pending(&repo, turn, &machine, &mut memo, &all).len(), 1);
    assert!(!memo[&repo]["unpushed"].is_null() && !memo[&repo]["turn"].is_null(), "{memo}");

    // With the commit's tree out of reach git still lists the commit, but not its files.
    let tree = kit_base::exec::git(&["rev-parse", "HEAD^{tree}"], &repo, &machine).trim().to_string();
    let (object, away) = (dir.path(&format!("repo/.git/objects/{}/{}", &tree[..2], &tree[2..])), dir.path("tree"));
    std::fs::rename(&object, &away).expect("out of reach");
    let mut memo = json!({});
    pending(&repo, turn, &machine, &mut memo, &all);
    assert!(memo[&repo]["turn"].is_null(), "{memo}");
    std::fs::rename(&away, &object).expect("back");
    pending(&repo, turn, &machine, &mut memo, &all);
    assert_eq!(memo[&repo]["turn"]["commits"].as_array().map(Vec::len), Some(1), "{memo}");
}
