//! The port against the JavaScript on a turn that committed: a silent reply, a receipt, a turn with no commit. Then an
//! ordinary stop starts no git.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_core::testing::TestCall;
use hook_land_alert::CHECK;
use hook_parity::Side;
use serde_json::json;
use stop_fixture::{assistant, costs_little, jsonl, user};

/// Outputs are compared before files; the listing is kept in a file named after the fixture folder, which names its side.
fn agreed(rows: &[serde_json::Value]) -> i32 {
    agreed_on(rows, landed)
}

fn agreed_on(rows: &[serde_json::Value], seed: impl Fn(&Side)) -> i32 {
    agreed_carrying(rows, "", seed)
}

/// `carried` is the reply the payload holds.
fn agreed_carrying(rows: &[serde_json::Value], carried: &str, seed: impl Fn(&Side)) -> i32 {
    let report = hook_parity::compare(
        CHECK,
        |side| {
            side.write("t.jsonl", &jsonl(rows));
            seed(side);
        },
        |side| json!({ "hook_event_name": "Stop", "session_id": "parity", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir), "last_assistant_message": carried }),
    );
    if let Err(why) = &report.verdict {
        assert!(why.contains("differs: state/") || why.contains("differs: kit.sqlite"), "{why}");
    }
    assert_eq!(report.rust.status, report.javascript.status, "{:?}", report.rust);
    report.javascript.status
}

/// A commit dated after the fixture's prompt.
fn landed(side: &Side) {
    committed(side, "2026-06-15T09:00:05Z");
    stop_fixture::hydrate(side, &side.repo);
}

fn committed(side: &Side, date: &str) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("repo/src/a.rs", "fn a() {}\n");
    side.git(&["add", "-A"]);
    let dated = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "a counter (KIT-T1)"])
        .current_dir(&side.repo)
        .env_clear()
        .envs(side.env.iter())
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .status()
        .expect("git");
    assert!(dated.success());
}

#[test]
fn a_landing_is_reported_as_the_javascript_reports_it() {
    assert_eq!(agreed(&[user("go"), assistant("The counter works.")]), 2);
    assert_eq!(agreed(&[user("go"), assistant("Landed. UAT: run the counter and read it.")]), 0);
}

/// A stop on a turn that committed nothing, the prompt-time notice having listed a commit for this session.
fn after_a_notice(reply: &str) -> i32 {
    after_a_notice_in(&[user("go"), assistant(reply)])
}

fn after_a_notice_in(rows: &[serde_json::Value]) -> i32 {
    after_a_notice_carrying(rows, "")
}

fn after_a_notice_carrying(rows: &[serde_json::Value], carried: &str) -> i32 {
    agreed_carrying(rows, carried, |side| {
        side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        stop_fixture::hydrate(side, &side.repo);
        let turns = kit_store::turn_state::TurnStore { dir: format!("{}/state", side.dir), uid: None, dry_run: false };
        turns.write(&side.repo, &json!({ "listed": ["0123456789abcdef0123456789abcdef01234567"] }), "landed-notice-parity");
    })
}

#[test]
fn a_commit_the_notice_listed_is_named_by_some_reply() {
    assert_eq!(after_a_notice("The helper finished."), 2);
    assert_eq!(after_a_notice("The helper's work is in as 0123456."), 0);
    assert_eq!(after_a_notice("The helper finished. [no-alert: not his work]"), 0);
}

#[test]
fn a_waiver_with_its_reason_answers_for_every_commit_listed_so_far() {
    let side = Side::new("waived");
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let turns = kit_store::turn_state::TurnStore { dir: format!("{}/state", side.dir), uid: None, dry_run: false };
    let list = |shas: &[&str]| turns.write(&side.repo, &json!({ "listed": shas }), "landed-notice-s");
    let held = |reply: &str| {
        side.write("t.jsonl", &jsonl(&[user("go"), assistant(reply)]));
        call(&side).run(CHECK).expect("a verdict").is_refusal()
    };
    let [first, second, third] =
        ["0123456789abcdef0123456789abcdef01234567", "89abcdef0123456789abcdef0123456789abcdef", "fedcba9876543210fedcba9876543210fedcba98"];
    list(&[first]);
    assert!(!held("The helper finished. [no-alert: not his work]"));
    assert!(!held("Nothing more to report."), "a commit already waived");
    list(&[first, second]);
    assert!(held("Nothing more to report."), "a commit listed after the waiver");
    list(&[first, second, third]);
    assert!(!held("Done. [no-alert]"));
    assert!(!held("Write [no-alert: <reason>] to pass."));
    assert!(held("Nothing more to report."), "a tag without a reason answers for its own reply alone");
}

/// The transcript may not hold the reply being judged yet: its newest entry is then an earlier reply (KIT-T2436).
#[test]
fn a_reply_not_yet_in_the_transcript_leaves_the_earlier_naming_standing() {
    let rows = [user("go"), assistant("The helper's work is in as 0123456."), user("go on")];
    assert_eq!(after_a_notice_carrying(&rows, "The hook is faster."), 0);
}

#[test]
fn a_reply_before_a_context_summary_still_names_its_commit() {
    let summarised = [
        user("go"),
        assistant("The helper's work is in as 0123456."),
        json!({ "type": "system", "subtype": "compact_boundary", "content": "Conversation compacted" }),
        json!({ "type": "user", "isCompactSummary": true, "message": { "role": "user", "content": "Summary of the session." } }),
        user("go on"),
        assistant("Nothing more to report."),
    ];
    assert_eq!(after_a_notice_in(&summarised), 0);
}

#[test]
fn a_turn_without_a_commit_says_nothing() {
    let quiet = stop_fixture::agree_in(CHECK, &[user("go"), assistant("Nothing changed.")], json!({}), |side| side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n"));
    assert_eq!(quiet.javascript.status, 0);
}

fn call(side: &Side) -> TestCall {
    let payload = json!({ "hook_event_name": "Stop", "session_id": "s", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) });
    side.env.iter().fold(TestCall::new(payload).cwd(&side.repo), |call, (name, value)| call.env(name, value))
}

#[test]
fn a_commit_older_than_the_prompt_starts_no_git() {
    let side = Side::new("older");
    side.write("t.jsonl", &jsonl(&[user("go"), assistant("Nothing changed.")]));
    committed(&side, "2026-06-14T09:00:00Z");
    call(&side).assert_within(CHECK, CHECK.budget()).expect("no program");
}

#[test]
fn one_landing_is_alerted_once() {
    let side = Side::new("once");
    side.write("t.jsonl", &jsonl(&[user("go"), assistant("The counter works.")]));
    landed(&side);
    assert!(call(&side).run(CHECK).expect("a verdict").is_refusal());
    assert!(!call(&side).run(CHECK).expect("a verdict").is_refusal());
}

/// An open urgent bug whose `files:` list names the landed file, and the database holding it.
fn with_bug(side: &Side) {
    side.write(
        "repo/.ai/tickets/KIT-T7-counter.md",
        "---\nid: KIT-T7\ntitle: Counter crashes at zero\ntype: bug\nstatus: todo\npriority: high\nfiles: [src/a.rs]\n---\n",
    );
    landed(side);
}

#[test]
fn an_open_bug_on_the_landed_file_is_named_as_the_javascript_names_it() {
    let reply = "Landed. UAT: run the counter and read it.";
    let report = hook_parity::compare(
        CHECK,
        |side| {
            side.write("t.jsonl", &jsonl(&[user("go"), assistant(reply)]));
            with_bug(side);
        },
        |side| json!({ "hook_event_name": "Stop", "session_id": "parity", "cwd": side.repo, "transcript_path": format!("{}/t.jsonl", side.dir) }),
    );
    if let Err(why) = &report.verdict {
        assert!(why.contains("differs: state/") || why.contains("kit.sqlite"), "{why}");
    }
    assert_eq!((report.javascript.status, report.rust.status), (2, 2), "{:?}", report.rust);
    assert!(report.rust.stderr.contains("OPEN BUG on this landing: KIT-T7"), "{:?}", report.rust);
}

/// Every commit, file and ticket more was a git call or a read file more: a landing asks git five times at most.
#[test]
fn a_landing_beside_many_open_bugs_costs_little() {
    const COMMITS: usize = 10;
    const BUGS: usize = 300;
    let side = Side::new("many");
    side.write("t.jsonl", &jsonl(&[user("go"), assistant("Landed. UAT: run the counter and read it.")]));
    for n in 0..BUGS {
        // One in fifty speaks of a landed file.
        let named = if n % 50 == 0 { "src/a.rs" } else { "src/elsewhere.rs" };
        let text = format!("---\nid: KIT-T{}\ntitle: Counter crashes {n}\ntype: bug\nstatus: todo\npriority: high\n---\nSee {named}.\n", n + 100);
        side.write(&format!("repo/.ai/tickets/KIT-T{}-x.md", n + 100), &text);
    }
    for n in 0..COMMITS {
        side.write(&format!("repo/src/b{n}.rs"), "fn b() {}\n");
        committed(&side, "2026-06-15T09:00:05Z");
    }
    stop_fixture::hydrate(&side, &side.repo);
    let mut stop = call(&side).build();
    stop.env = stop.env.for_event();
    let refusal = CHECK.run(&stop).expect("a verdict").refusal.unwrap_or_default();
    assert_eq!(refusal.matches("OPEN BUG on this landing").count(), BUGS / 50, "{refusal}");
    let starts = stop.env.starts() + stop.env.shared_starts();
    assert!(starts <= 5, "{starts} programs");
}

#[test]
fn a_bug_that_could_not_be_looked_up_is_named_at_the_next_stop() {
    let side = Side::new("no-db");
    side.write("t.jsonl", &jsonl(&[user("go"), assistant("Landed. UAT: run the counter and read it.")]));
    with_bug(&side);
    let blind = || call(&side).env("CLAUDE_KIT_DB", &format!("{}/none.sqlite", side.dir)).run(CHECK).expect("a verdict");
    assert!(blind().notes.contains("could not check"));
    assert!(!blind().is_refusal());
    let refusal = call(&side).run(CHECK).expect("a verdict").refusal.unwrap_or_default();
    assert!(refusal.contains("OPEN BUG on this landing: KIT-T7"), "{refusal}");
}

#[test]
fn an_ordinary_stop_costs_little() {
    costs_little(CHECK);
}
