//! The port against the JavaScript on a turn that committed: a silent reply, a receipt, a turn with no commit. Then an
//! ordinary stop starts no git.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_land_alert::CHECK;
use hook_parity::Side;
use serde_json::json;
use stop_fixture::{assistant, costs_little, jsonl, user};

/// Outputs are compared before files; the listing is kept in a file named after the fixture folder, which names its side.
fn agreed(rows: &[serde_json::Value]) -> i32 {
    let report = hook_parity::compare(
        CHECK,
        |side| {
            side.write("t.jsonl", &jsonl(rows));
            landed(side);
        },
        |side| json!({ "hook_event_name": "Stop", "session_id": "parity", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) }),
    );
    if let Err(why) = &report.verdict {
        assert!(why.contains("differs: state/"), "{why}");
    }
    report.javascript.status
}

/// A commit dated after the fixture's prompt.
fn landed(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("repo/src/a.rs", "fn a() {}\n");
    side.git(&["add", "-A"]);
    let dated = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "a counter (KIT-T1)"])
        .current_dir(&side.repo)
        .env_clear()
        .envs(side.env.iter())
        .env("GIT_AUTHOR_DATE", "2026-06-15T09:00:05Z")
        .env("GIT_COMMITTER_DATE", "2026-06-15T09:00:05Z")
        .status()
        .expect("git");
    assert!(dated.success());
}

#[test]
fn a_landing_is_reported_as_the_javascript_reports_it() {
    assert_eq!(agreed(&[user("go"), assistant("The counter works.")]), 2);
    assert_eq!(agreed(&[user("go"), assistant("Landed. UAT: run the counter and read it.")]), 0);
}

#[test]
fn a_turn_without_a_commit_says_nothing() {
    let quiet = stop_fixture::agree_in(CHECK, &[user("go"), assistant("Nothing changed.")], json!({}), |side| side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n"));
    assert_eq!(quiet.javascript.status, 0);
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
